
mod captcha;
mod cards;
mod live;

use std::cell::RefCell;

use exports::sunbird::plugin::ui_handler::Event as HostEvent;
use questcord_core::{
   CardAction,
   Config,
   Engine,
   Event,
   HttpOutcome,
   Op,
   Phase,
   Quest,
   QUEUE_STORAGE_KEY,
   QUESTS_PATH,
   REFRESH_INTERVAL_MS,
};
use sunbird::plugin::{
   discord::{
      self,
      RequestError,
      Response,
   },
   discord_write::{
      self,
      Write,
      WriteMethod,
   },
   gateway::{
      self,
      Filter,
      Payload,
      Subscription,
   },
   host::{
      current_user,
      defer,
      now,
      sleep,
   },
   http,
   log::{
      self,
      Level,
   },
   settings,
   storage,
   types::Place,
   ui as sdk_ui,
};

use crate::captcha::{
   CaptchaChallenge,
   Provider,
   solve_captcha,
};
use crate::cards::{
   Cards,
   card_token,
};
use crate::live::Live;

const TICK_MS: u32 = 400;
const POST_WRITE_REFRESH_MS: u64 = 1_500;
const MAX_HISTORY: usize = 200;
const AUTO_RETRY_MS: u64 = 30_000;
const SKIPPED_STORAGE_KEY: &str = "skipped";
const JOIN_DISCORD_KEY: &str = "joinDiscord";
const DISCORD_INVITE: &str = "https://discord.gg/z6EAqeK48p";


#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "showNotifications",
      title = "Show notifications",
      description = "Show toasts and banners for quest events",
      default = true
   )]
   show_notifications: bool,
   #[setting(
      key = "queuePreference",
      title = "Queue preference",
      description = "videos, games, or mixed",
      default = "videos"
   )]
   queue_preference:   String,
   #[setting(
      key = "autoEnrollQuests",
      title = "Auto enroll",
      description = "Add matching quests to the queue as they appear",
      default = true
   )]
   auto_enroll_quests: bool,
   #[setting(
      key = "activityHeartbeat",
      title = "Activity heartbeat",
      description = "fast, normal, or slow",
      default = "fast"
   )]
   activity_heartbeat: String,
   #[setting(
      key = "debugMode",
      title = "Debug mode",
      description = "Log extra detail to the console",
      default = false
   )]
   debug_mode:         bool,
   #[setting(
      key = "captchaProvider",
      title = "Captcha provider",
      description = "yescaptcha, nocaptchaai, nopecha, noptcha, nonecap, or capsolver",
      default = "yescaptcha"
   )]
   captcha_provider:   String,
   #[setting(
      key = "captchaApiKey",
      title = "Captcha API key",
      description = "API key for the selected captcha provider",
      default = "",
      secret
   )]
   captcha_api_key:    String,
}

impl Options {
   fn define_with_join() {
      let mut specs = Self::specs().to_vec();
      specs.push(settings::Spec {
         key:         JOIN_DISCORD_KEY.to_owned(),
         title:       "Join our Discord".to_owned(),
         description: Some("Get help, updates and quest tips".to_owned()),
         kind:        settings::Kind::Button(None),
      });
      settings::define(&specs);
   }

   fn queue_preference(&self) -> String {
      let value = self.queue_preference.trim();
      if value.eq_ignore_ascii_case("games") {
         "games".to_owned()
      } else if value.eq_ignore_ascii_case("mixed") {
         "mixed".to_owned()
      } else {
         "videos".to_owned()
      }
   }

   fn activity_heartbeat(&self) -> String {
      let value = self.activity_heartbeat.trim();
      if value.eq_ignore_ascii_case("normal") {
         "normal".to_owned()
      } else if value.eq_ignore_ascii_case("slow") {
         "slow".to_owned()
      } else {
         "fast".to_owned()
      }
   }

   fn to_config(&self) -> Config {
      Config {
         show_notifications: self.show_notifications,
         queue_preference:   self.queue_preference(),
         auto_enroll_quests: self.auto_enroll_quests,
         activity_heartbeat: self.activity_heartbeat(),
         video_concurrency:  2.0,
         game_concurrency:   1.0,
         debug_mode:         self.debug_mode,
      }
   }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hook {
   Worker,
   Gateway,
   Ui(u32),
}

impl From<Hook> for u32 {
   fn from(tag: Hook) -> Self {
      match tag {
         Hook::Worker => 0,
         Hook::Gateway => 2,
         Hook::Ui(number) => number,
      }
   }
}

impl TryFrom<u32> for Hook {
   type Error = u32;

   fn try_from(tag: u32) -> Result<Self, Self::Error> {
      if tag == 0 {
         Ok(Hook::Worker)
      } else if tag == 2 {
         Ok(Hook::Gateway)
      } else if let Some(token) = card_token(tag) {
         Ok(Hook::Ui(token))
      } else if live::owns(tag) {
         Ok(Hook::Ui(tag))
      } else {
         Err(tag)
      }
   }
}


struct State {
   quests:             Vec<Quest>,
   quests_loaded:      bool,
   fetch_in_flight:    bool,
   last_fetch_ms:      u64,
   earliest_fetch_ms:  u64,
   refresh_requested:  bool,
   seen_quest_ids:     Vec<String>,
   first_sync:         bool,
   engine:             Engine,
   retry_at_ms:        Option<u64>,
   auto_retry_used:    bool,
   skipped_ids:        Vec<String>,
   cfg:                Config,
   captcha_provider:   Provider,
   captcha_api_key:    String,
   cards:              Cards,
   live:               Live,
   pause_focus:        Option<String>,
   owner:              Option<u64>,
   _gateway:           Vec<Subscription>,
}

impl State {
   fn new(
      engine: Engine,
      cfg: Config,
      captcha_provider: Provider,
      captcha_api_key: String,
   ) -> Self {
      Self {
         quests: Vec::new(),
         quests_loaded: false,
         fetch_in_flight: false,
         last_fetch_ms: 0,
         earliest_fetch_ms: 0,
         refresh_requested: true,
         seen_quest_ids: Vec::new(),
         first_sync: true,
         engine,
         retry_at_ms: None,
         auto_retry_used: false,
         skipped_ids: Vec::new(),
         cfg,
         captcha_provider,
         captcha_api_key,
         cards: Cards::new(),
         live: Live::new(),
         pause_focus: None,
         owner: None,
         _gateway: Vec::new(),
      }
   }
}

thread_local! {
   static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
   static QUEUE_SAVING: RefCell<bool> = const { RefCell::new(false) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
   STATE.with(|slot| {
      let mut borrow = slot.borrow_mut();
      let state = borrow
         .get_or_insert_with(|| {
            State::new(
               Engine::default(),
               Config::default(),
               Provider::YesCaptcha,
               String::new(),
            )
         });
      f(state)
   })
}

fn now_ms() -> u64 {
   now()
}

fn owner_key(base: &str, owner: Option<u64>) -> String {
   match owner {
      Some(id) => format!("{base}:{id}"),
      None => base.to_owned(),
   }
}

fn save_queue(state: &State) {
   let json = state.engine.to_json();
   if let Err(err) = storage::set(&owner_key(QUEUE_STORAGE_KEY, state.owner), &json) {
      log::write(
         Level::Warn,
         &format!("Questcord: saving queue failed: {err:?}"),
      );
   }
   let skipped = questcord_core::Json::Arr(
      state
         .skipped_ids
         .iter()
         .cloned()
         .map(questcord_core::Json::Str)
         .collect(),
   )
   .to_text();
   if let Err(err) = storage::set(&owner_key(SKIPPED_STORAGE_KEY, state.owner), &skipped) {
      log::write(
         Level::Warn,
         &format!("Questcord: saving skipped quests failed: {err:?}"),
      );
   }
}

fn load_skipped(owner: Option<u64>) -> Vec<String> {
   storage::get(&owner_key(SKIPPED_STORAGE_KEY, owner))
      .and_then(|text| questcord_core::Json::parse(&text))
      .map(|json| {
         json.items()
            .iter()
            .filter_map(|entry| entry.as_str().map(str::to_owned))
            .collect()
      })
      .unwrap_or_default()
}


fn request_error_text(err: RequestError) -> String {
   match err {
      RequestError::NoSessionYet => "the Discord session is not ready yet".to_owned(),
      RequestError::BadPath => "the request path was rejected".to_owned(),
      RequestError::Network => "network error".to_owned(),
   }
}

fn classify(method: &str, op: &Op, response: &Response) -> HttpOutcome {
   if (200..300).contains(&response.status) {
      return HttpOutcome::Ok;
   }
   let parsed = discord_error(&response.body);
   let message = parsed.as_ref().map(|(_, message)| message.clone());
   let shown = message.as_deref().unwrap_or_else(|| {
      let body = response.body.trim();
      if body.is_empty() { "(empty body)" } else { body }
   });
   let shown: String = shown.chars().take(300).collect();
   let retry_after_ms = if response.status == 429 {
      questcord_core::retry_after_ms(&response.body, None)
   } else {
      None
   };
   let wait_note = retry_after_ms.map_or_else(String::new, |ms| {
      format!(" (retry after {}s)", ms.div_ceil(1000))
   });
   log::write(
      Level::Warn,
      &format!(
         "Questcord: {method} {} -> HTTP {}: {shown}{wait_note}",
         op.path(),
         response.status
      ),
   );
   if let Some(code) = parsed.as_ref().and_then(|(code, _)| *code)
      && matches!(code, 10_008 | 26_0010)
   {
      return HttpOutcome::Rejected {
         code,
         message: shown,
      };
   }
   if response.status == 403 && matches!(op, Op::Claim { .. }) {
      return HttpOutcome::Rejected {
         code:    10_008,
         message: shown,
      };
   }
   HttpOutcome::Status {
      code: response.status,
      retry_after_ms,
      message,
   }
}

async fn send_op(op: &Op) -> (HttpOutcome, String) {
   send_op_with_headers(op, Vec::new()).await
}

async fn send_op_with_headers(
   op: &Op,
   headers: Vec<(String, String)>,
) -> (HttpOutcome, String) {
   if op.is_read() {
      return match discord::get(op.path()).await {
         Ok(response) => (classify("GET", op, &response), response.body),
         Err(err) => (HttpOutcome::Network(request_error_text(err)), String::new()),
      };
   }
   let request = Write {
      method: WriteMethod::Post,
      path:   op.path(),
      body:   op.body(),
   };
   let result = if headers.is_empty() {
      discord_write::send(request).await
   } else {
      discord_write::send_with_headers(request, headers).await
   };
   match result {
      Ok(response) => (classify("POST", op, &response), response.body),
      Err(err) => (HttpOutcome::Network(request_error_text(err)), String::new()),
   }
}

fn activity_channel_from(body: &str) -> Option<String> {
   let json = questcord_core::Json::parse(body)?;
   let mut direct = None;
   let mut group = None;
   for channel in json.items() {
      let Some(id) = channel.get("id").and_then(questcord_core::Json::as_str) else {
         continue;
      };
      if channel.get("recipients").map_or(&[][..], questcord_core::Json::items).is_empty() {
         continue;
      }
      let kind = channel.get("type").and_then(questcord_core::Json::as_f64).unwrap_or(0.0);
      match kind as u32 {
         1 if direct.is_none() => direct = Some(id.to_owned()),
         3 if group.is_none() => group = Some(id.to_owned()),
         _ => {},
      }
   }
   direct.or(group)
}

fn merge_status(quests: &mut [Quest], quest_id: &str, body: &str) -> bool {
   let Some(json) = questcord_core::Json::parse(body) else {
      return false;
   };
   let Some(quest) = quests.iter_mut().find(|quest| quest.id == quest_id) else {
      return false;
   };
   quest.apply_status(&json)
}

fn discord_error(body: &str) -> Option<(Option<u32>, String)> {
   let json = questcord_core::Json::parse(body)?;
   let source = json
      .get("errors")
      .and_then(|errors| errors.items().first().cloned())
      .unwrap_or_else(|| json.clone());
   let message = source
      .get("message")
      .and_then(questcord_core::Json::as_str)
      .or_else(|| json.get("message").and_then(questcord_core::Json::as_str))
      .map(str::to_owned)
      .unwrap_or_else(|| source.to_text());
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "Discord error codes are small positive integers"
   )]
   let code = source
      .get("code")
      .and_then(questcord_core::Json::as_f64)
      .or_else(|| json.get("code").and_then(questcord_core::Json::as_f64))
      .map(|code| code as u32);
   Some((code, message.chars().take(300).collect()))
}

fn claim_confirmed(body: &str) -> bool {
   let Some(json) = questcord_core::Json::parse(body) else {
      return false;
   };
   let present = |value: Option<&questcord_core::Json>| {
      value.is_some_and(|json| !json.is_null())
   };
   if json.get("errors").is_some_and(|errors| !errors.items().is_empty()) {
      return false;
   }
   if present(json.get("claimed_at")) {
      return true;
   }
   [
      "user_status",
      "userStatus",
      "quest_user_status",
      "questUserStatus",
   ]
   .iter()
   .any(|key| json.get(key).is_some_and(|nested| present(nested.get("claimed_at"))))
}

async fn fetch_quests() {
   let now = now_ms();
   with_state(|state| {
      state.fetch_in_flight = true;
      state.last_fetch_ms = now;
   });

   let result = discord::get(QUESTS_PATH.to_owned()).await;
   let now = now_ms();

   let (quests, retry_soon) = match result {
      Ok(response) if (200..300).contains(&response.status) => {
         (questcord_core::parse_quests(&response.body), false)
      },
      Ok(response) if response.status == 429 => {
         let wait = questcord_core::retry_after_ms(&response.body, None).unwrap_or(5_000);
         with_state(|state| {
            state.earliest_fetch_ms = now.saturating_add(wait.max(1_000));
         });
         (None, true)
      },
      Ok(_) => (None, false),
      Err(RequestError::NoSessionYet) => {
         with_state(|state| {
            state.earliest_fetch_ms = now.saturating_add(2_000);
         });
         (None, true)
      },
      Err(err) => {
         log::write(
            Level::Debug,
            &format!("Questcord: quest fetch failed: {}", request_error_text(err)),
         );
         (None, false)
      },
   };

   let events = with_state(|state| {
      state.fetch_in_flight = false;
      state.last_fetch_ms = now;
      let Some(quests) = quests else {
         if !retry_soon {
            state.refresh_requested = false;
            state.earliest_fetch_ms = now.saturating_add(5_000);
         }
         return Vec::new();
      };
      state.quests_loaded = true;
      state.refresh_requested = false;

      let cfg = state.cfg.clone();
      let mut events = Vec::new();

      let mut fresh = Vec::new();
      for quest in &quests {
         if !state.seen_quest_ids.iter().any(|id| id == &quest.id)
            && !quest.claimed
         {
            fresh.push(quest.clone());
         }
      }
      if state.first_sync {
         state.first_sync = false;
      } else if cfg.show_notifications && !fresh.is_empty() {
         let names = fresh
            .iter()
            .map(|quest| quest.name.clone())
            .collect::<Vec<_>>()
            .join(", ");
         let title = if fresh.len() == 1 {
            "New quest".to_owned()
         } else {
            format!("{} new quests", fresh.len())
         };
         events.push(Event::Notify {
            title,
            body: names,
         });
      }
      state.seen_quest_ids = quests.iter().map(|quest| quest.id.clone()).collect();

      events.extend(state.engine.sync(&quests, &cfg, now));
      state.quests = quests;
      events
   });

   with_state(|state| save_queue(state));
   handle_events(events);
}

fn handle_events(events: Vec<Event>) {
   let cfg = with_state(|state| state.cfg.clone());
   for event in events {
      match event {
         Event::Info(message) => {
            if cfg.debug_mode {
               log::write(Level::Info, &format!("Questcord: {message}"));
            }
         },
         Event::Toast(message) => {
            if cfg.show_notifications {
               sdk_ui::toast(&format!("Questcord: {message}"));
            } else if cfg.debug_mode {
               log::write(Level::Info, &format!("Questcord: {message}"));
            }
         },
         Event::Notify { title, body } => {
            if cfg.show_notifications {
               sdk_ui::notify(&title, Some(&body), false);
            }
         },
      }
   }
}


fn refresh_cards() {
   let now = now_ms();
   with_state(|state| {
      state.cards.sync(&state.engine, &state.quests, &state.cfg, now);
      state
         .live
         .sync(&state.engine, &state.quests, state.pause_focus.as_deref(), now);
   });
}

fn apply_panel_press(tag: u32) {
   let now = now_ms();
   let mut persist = false;
   let mut events = Vec::new();
   with_state(|state| {
      if tag == live::RETRY_TAG {
         state.engine.reset_failed();
         state.engine.start(now);
         state.pause_focus = None;
         state.retry_at_ms = None;
         state.auto_retry_used = false;
         persist = true;
      } else if tag == live::TOGGLE_TAG {
         if state.engine.running {
            state.pause_focus = state
               .engine
               .active()
               .map(|item| item.quest_id.clone())
               .or_else(|| state.pause_focus.clone());
            state.engine.stop();
         } else {
            state.engine.start(now);
            state.pause_focus = None;
            state.retry_at_ms = None;
            state.auto_retry_used = false;
         }
         persist = true;
      } else if tag == live::AUTO_CLAIM_TAG {
         state.engine.toggle_auto_claim();
         persist = true;
      } else {
         let active = live::focus_id(&state.engine, state.pause_focus.as_deref())
            .map(str::to_owned);
         if let Some(id) = active
            && state.engine.remove(&id)
         {
            if !state.skipped_ids.iter().any(|entry| entry == &id) {
               state.skipped_ids.push(id);
            }
            state.pause_focus = None;
            events.push(Event::Toast("Stopped the current quest".to_owned()));
            persist = true;
         }
      }
   });
   if persist {
      with_state(|state| save_queue(state));
   }
   handle_events(events);
   refresh_cards();
}

fn apply_card_press(token: u32) {
   let now = now_ms();
   let mut persist = false;
   with_state(|state| {
      let Some(quest_id) = state.cards.quest_for(token).map(str::to_owned) else {
         return;
      };
      let Some((name, action)) = state
         .quests
         .iter()
         .find(|quest| quest.id == quest_id)
         .map(|quest| {
            (
               quest.name.clone(),
               state.engine.card_action(quest, &state.quests, &state.cfg),
            )
         })
      else {
         return;
      };
      match action {
         CardAction::AutoComplete | CardAction::QueueIt => {
            if let Some(item) = state.engine.item(&quest_id) {
               if !matches!(item.phase, Phase::Failed | Phase::Paused) {
                  state.skipped_ids.retain(|entry| entry != &quest_id);
                  return;
               }
               state.engine.remove(&quest_id);
            }
            state.skipped_ids.retain(|entry| entry != &quest_id);
            let added = state.engine.add(&quest_id);
            let started = !state.engine.running;
            if started {
               state.engine.start(now);
               state.pause_focus = None;
               state.retry_at_ms = None;
               state.auto_retry_used = false;
            }
            if added || started {
               let message = if action == CardAction::AutoComplete {
                  format!("auto-completing {name}")
               } else {
                  format!("queued {name}")
               };
               log::write(Level::Info, &format!("Questcord: {message}"));
               persist = true;
            }
         },
         CardAction::StartQuestFirst | CardAction::Unsupported => {},
      }
   });
   if persist {
      with_state(|state| save_queue(state));
   }
   refresh_cards();
}


async fn tick() {
   if let Some(user) = current_user() {
      let changed = with_state(|state| state.owner != Some(user));
      if changed {
         QuestCord::account_switched(user).await;
      }
   }
   let now = now_ms();
   let (due, blocked) = with_state(|state| {
      let due = state.refresh_requested
         || now.saturating_sub(state.last_fetch_ms) >= REFRESH_INTERVAL_MS;
      let blocked = state.fetch_in_flight || now < state.earliest_fetch_ms;
      (due, blocked)
   });
   if due && !blocked {
      fetch_quests().await;
   }

   let now = now_ms();
   with_state(|state| {
      if state.quests_loaded && !state.quests.is_empty() && !state.skipped_ids.is_empty() {
         let skipped = std::mem::take(&mut state.skipped_ids);
         state.skipped_ids = skipped
            .into_iter()
            .filter(|id| {
               state
                  .quests
                  .iter()
                  .any(|quest| &quest.id == id && !quest.completed && !quest.claimed && !quest.expired(now))
            })
            .collect();
      }
   });

   let auto_enroll = with_state(|state| state.cfg.auto_enroll_quests);
   if auto_enroll {
      let added = with_state(|state| {
         let mut added = Vec::new();
         if !state.quests_loaded {
            return added;
         }
         let now = now_ms();
         let waiting_enroll = state.engine.items.iter().any(|item| {
            state
               .quests
               .iter()
               .find(|quest| quest.id == item.quest_id)
               .is_some_and(|quest| !quest.enrolled)
         });
         let candidates = state
            .quests
            .iter()
            .filter(|quest| {
               quest.addable()
                  && !quest.expired(now)
                  && !state.engine.contains(&quest.id)
                  && !state.skipped_ids.iter().any(|id| id == &quest.id)
                  && (quest.enrolled || !waiting_enroll)
            })
            .map(|quest| (quest.id.clone(), quest.name.clone(), quest.enrolled))
            .collect::<Vec<_>>();
         for (id, name, enrolled) in candidates {
            if !enrolled && waiting_enroll {
               continue;
            }
            if state.engine.add(&id) {
               added.push(name);
               if !enrolled {
                  break;
               }
            }
         }
         if !added.is_empty() {
            save_queue(state);
         }
         added
      });
      if !added.is_empty() {
         log::write(
            Level::Info,
            &format!("Questcord: auto-enrolled {}", added.join(", ")),
         );
      }
   }

   let now = now_ms();
   let retried = with_state(|state| {
      if !state.engine.running {
         return false;
      }
      if !state.engine.has_failed() {
         state.retry_at_ms = None;
         state.auto_retry_used = false;
         return false;
      }
      if state.auto_retry_used {
         return false;
      }
      let at = *state.retry_at_ms.get_or_insert_with(|| now.saturating_add(AUTO_RETRY_MS));
      if now < at {
         return false;
      }
      state.engine.reset_failed();
      state.engine.start(now);
      state.retry_at_ms = None;
      state.auto_retry_used = true;
      save_queue(state);
      true
   });
   if retried {
      log::write(Level::Info, "Questcord: auto-retrying failed quests once");
   }

   let now = now_ms();
   let plan = with_state(|state| {
      if !state.quests_loaded {
         return None;
      }
      state.engine.plan(&state.quests, &state.cfg, now)
   });

   if let Some(op) = plan {
      if with_state(|state| state.cfg.debug_mode) {
         log::write(Level::Debug, &format!("Questcord: {}", op.describe()));
      }
      let (mut outcome, mut body) = send_op(&op).await;
      let mut captcha = if matches!(op, Op::Enroll { .. } | Op::Claim { .. }) {
         CaptchaChallenge::from_body(&body)
      } else {
         None
      };
      if let Some(challenge) = &captcha {
         let (provider, api_key) = with_state(|state| {
            (
               state.captcha_provider,
               state.captcha_api_key.trim().to_owned(),
            )
         });
         if api_key.is_empty() {
            log::write(
               Level::Info,
               &format!(
                  "Questcord: captcha required, no {} API key configured",
                  provider.label()
               ),
            );
         } else {
            log::write(
               Level::Info,
               &format!("Questcord: solving captcha with {}", provider.label()),
            );
            match solve_captcha(provider, &api_key, challenge).await {
               Ok(solved) => {
                  let headers = challenge.retry_headers(&solved);
                  let (retry_outcome, retry_body) =
                     send_op_with_headers(&op, headers).await;
                  outcome = retry_outcome;
                  body = retry_body;
                  captcha = CaptchaChallenge::from_body(&body);
               },
               Err(err) => {
                  log::write(
                     Level::Warn,
                     &format!("Questcord: captcha solve failed: {err}"),
                  );
               },
            }
         }
      }
      if matches!(outcome, HttpOutcome::Ok) && matches!(op, Op::Claim { .. }) && !claim_confirmed(&body) {
         let parsed = discord_error(&body);
         let reason = parsed
            .as_ref()
            .map(|(_, message)| message.clone())
            .unwrap_or_else(|| "reward not confirmed".to_owned());
         log::write(Level::Warn, &format!("Questcord: claim not confirmed: {reason}"));
         outcome = match parsed.and_then(|(code, _)| code) {
            Some(code @ (10_008 | 26_0010)) => HttpOutcome::Rejected { code, message: reason },
            _ => HttpOutcome::Status {
               code: 200,
               retry_after_ms: None,
               message: Some(reason),
            },
         };
      }
      let now = now_ms();
      let events = with_state(|state| {
         let mut events = state
            .engine
            .on_result(&op, &outcome, &state.quests, &state.cfg, now);
         let succeeded = matches!(outcome, HttpOutcome::Ok);
         match &op {
            Op::Enroll { quest_id, .. } if succeeded => {
               if merge_status(&mut state.quests, quest_id, &body) {
                  events.extend(state.engine.sync(&state.quests, &state.cfg, now));
               }
               state.refresh_requested = true;
               state.earliest_fetch_ms =
                  state.earliest_fetch_ms.max(now.saturating_add(POST_WRITE_REFRESH_MS));
            },
            Op::Claim { quest_id, .. } if succeeded => {
               if merge_status(&mut state.quests, quest_id, &body) {
                  events.extend(state.engine.sync(&state.quests, &state.cfg, now));
               }
               state.refresh_requested = true;
               state.earliest_fetch_ms =
                  state.earliest_fetch_ms.max(now.saturating_add(POST_WRITE_REFRESH_MS));
            },
            Op::VideoProgress { quest_id, timestamp } => {
               let required = state
                  .quests
                  .iter()
                  .find(|quest| &quest.id == quest_id)
                  .map_or(0, |quest| quest.required_seconds);
               if succeeded {
                  if merge_status(&mut state.quests, quest_id, &body) {
                     events.extend(state.engine.sync(&state.quests, &state.cfg, now));
                  }
                  state.refresh_requested = true;
                  state.earliest_fetch_ms =
                     state.earliest_fetch_ms.max(now.saturating_add(1_000));
                  if *timestamp >= required {
                     state.earliest_fetch_ms =
                        state.earliest_fetch_ms.max(now.saturating_add(1_200));
                  }
               }
            },
            Op::ListChannels => {
               if succeeded {
                  match activity_channel_from(&body) {
                     Some(channel) => state.engine.set_activity_channel(Some(channel)),
                     None => log::write(
                        Level::Warn,
                        "Questcord: no DM channel to run the activity in",
                     ),
                  }
               }
            },
            Op::GameHeartbeat { quest_id, terminal, .. }
            | Op::ActivityHeartbeat { quest_id, terminal, .. } => {
               if succeeded {
                  if merge_status(&mut state.quests, quest_id, &body) {
                     events.extend(state.engine.sync(&state.quests, &state.cfg, now));
                  }
                  state.refresh_requested = true;
               }
               if *terminal {
                  state.refresh_requested = true;
                  state.earliest_fetch_ms =
                     state.earliest_fetch_ms.max(now.saturating_add(1_200));
               }
               if matches!(
                  &outcome,
                  HttpOutcome::Status {
                     code: 400 | 403 | 404,
                     ..
                  }
               ) {
                  state.engine.set_activity_channel(None);
               }
            },
            _ => {
               match &outcome {
                  HttpOutcome::Status { code: 429, retry_after_ms, .. } => {
                     let wait = retry_after_ms.unwrap_or(5_000).max(1_000);
                     state.earliest_fetch_ms =
                        state.earliest_fetch_ms.max(now.saturating_add(wait));
                  },
                  HttpOutcome::Status { .. }
                  | HttpOutcome::Rejected { .. }
                  | HttpOutcome::Network(_) => {
                     state.refresh_requested = true;
                     state.earliest_fetch_ms =
                        state.earliest_fetch_ms.max(now.saturating_add(2_000));
                  },
                  HttpOutcome::Ok => {},
               }
            },
         }
         if !succeeded && captcha.is_some() {
            events.extend(state.engine.on_captcha(op.quest_id(), now));
         }
         if let Op::Enroll { quest_id, .. } = &op
            && matches!(&outcome, HttpOutcome::Status { code: 404, .. })
            && !state.skipped_ids.iter().any(|id| id == quest_id)
         {
            state.skipped_ids.push(quest_id.clone());
         }
         save_queue(state);
         events
      });
      handle_events(events);
   }

   refresh_cards();
}


struct QuestCord;

#[sunbird_sdk::plugin(
   tags: Hook,
   grants: [gateway, discord_write, http],
   settings: Options,
   description: "Questcord-RS: runs video, play and activity quests automatically",
   version: "0.1.0-beta",
   author: "x0cc7",
   min_sunbird: "2026.12.19.2012",
)]
impl Plugin for QuestCord {
   async fn init() -> Result<(), String> {
      Options::define_with_join();
      let options = Options::load();
      let cfg = options.to_config();
      let captcha_provider = Provider::parse(&options.captcha_provider);
      let captcha_api_key = options.captcha_api_key;
      let now = now_ms();
      let owner = current_user();

      let mut engine = storage::get(&owner_key(QUEUE_STORAGE_KEY, owner))
         .and_then(|text| Engine::from_json(&text))
         .unwrap_or_default();
      let max = MAX_HISTORY;
      if engine.history.len() > max {
         let extra = engine.history.len() - max;
         engine.history.drain(0..extra);
      }
      engine.stop();
      engine.start(now);

      let filter = || Filter {
         channel: None,
         guild:   None,
         author:  None,
      };
      let mut gateway = Vec::new();
      for name in [
         "QUESTS_FETCH_CURRENT_QUESTS_SUCCESS",
         "QUESTS_USER_STATUS_UPDATE",
         "QUESTS_USER_COMPLETION_UPDATE",
      ] {
         if let Ok(sub) = gateway::subscribe(Hook::Gateway.into(), name, filter()) {
            gateway.push(sub);
         }
      }
      if gateway.is_empty() {
         log::write(
            Level::Debug,
            "Questcord: quest gateway events are not in this build, polling instead",
         );
      }

      let skipped_ids = load_skipped(owner);
      with_state(|state| {
         *state = State::new(engine, cfg, captcha_provider, captcha_api_key);
         state.owner = owner;
         state.skipped_ids = skipped_ids;
         state._gateway = gateway;
         save_queue(state);
      });
      refresh_cards();
      defer(Hook::Worker.into(), 0);
      Ok(())
   }

   async fn account_switched(user: u64) {
      let now = now_ms();
      let (events, fresh) = with_state(|state| {
         save_queue(state);
         let mut engine = storage::get(&owner_key(QUEUE_STORAGE_KEY, Some(user)))
            .and_then(|text| Engine::from_json(&text))
            .unwrap_or_default();
         if engine.history.len() > MAX_HISTORY {
            let extra = engine.history.len() - MAX_HISTORY;
            engine.history.drain(0..extra);
         }
         engine.stop();
         engine.start(now);
         state.engine = engine;
         state.owner = Some(user);
         state.skipped_ids = load_skipped(Some(user));
         state.quests.clear();
         state.quests_loaded = false;
         state.fetch_in_flight = false;
         state.last_fetch_ms = 0;
         state.earliest_fetch_ms = 0;
         state.refresh_requested = true;
         state.seen_quest_ids.clear();
         state.first_sync = true;
         state.retry_at_ms = None;
         state.auto_retry_used = false;
         state.pause_focus = None;
         let events = state.engine.sync(&state.quests, &state.cfg, now);
         save_queue(state);
         (events, true)
      });
      if fresh {
         handle_events(events);
         refresh_cards();
      }
   }

   async fn deferred(tag: Hook, _id: u64) {
      if tag != Hook::Worker {
         return;
      }
      loop {
         tick().await;
         sleep(TICK_MS).await;
      }
   }

   async fn setting_pressed(key: String) {
      if key == JOIN_DISCORD_KEY {
         let _ = http::open_url(DISCORD_INVITE);
      }
   }

   async fn setting_changed(_key: OptionsKey, settings: Options) {
      let cfg = settings.to_config();
      let captcha_provider = Provider::parse(&settings.captcha_provider);
      let captcha_api_key = settings.captcha_api_key;
      with_state(|state| {
         state.cfg = cfg;
         state.captcha_provider = captcha_provider;
         state.captcha_api_key = captcha_api_key;
      });
      log::write(Level::Info, "Questcord: setting saved");
      refresh_cards();
   }

   async fn gateway_event(tag: Hook, payload: &Payload) {
      if tag != Hook::Gateway {
         return;
      }
      let body = payload.json().to_text();
      if let Some(quests) = questcord_core::parse_quests(&body) {
         let events = with_state(|state| {
            let now = now_ms();
            let cfg = state.cfg.clone();
            let events = state.engine.sync(&quests, &cfg, now);
            state.quests = quests;
            state.quests_loaded = true;
            state.refresh_requested = false;
            state.last_fetch_ms = now;
            save_queue(state);
            events
         });
         handle_events(events);
         refresh_cards();
         return;
      }
      if let Some(json) = questcord_core::Json::parse(&body) {
         let status = json
            .get("user_status")
            .or_else(|| json.get("userStatus"))
            .unwrap_or(&json);
         let quest_id = status
            .get("quest_id")
            .or_else(|| status.get("questId"))
            .or_else(|| json.get("quest_id"))
            .or_else(|| json.get("questId"))
            .or_else(|| json.get("quest").and_then(|quest| quest.get("id")))
            .and_then(questcord_core::Json::as_str)
            .map(str::to_owned);
         if let Some(quest_id) = quest_id {
            let events = with_state(|state| {
               let now = now_ms();
               if !merge_status(&mut state.quests, &quest_id, &body) {
                  return Vec::new();
               }
               let events = state.engine.sync(&state.quests, &state.cfg, now);
               save_queue(state);
               events
            });
            handle_events(events);
            refresh_cards();
            return;
         }
      }
      with_state(|state| {
         state.refresh_requested = true;
         state.earliest_fetch_ms = 0;
      });
   }

   async fn ui_event(tag: Hook, event: HostEvent, _place: Place) {
      if !matches!(event, HostEvent::Press) {
         return;
      }
      match tag {
         Hook::Worker | Hook::Gateway => {},
         Hook::Ui(number) => {
            if live::owns(number) {
               apply_panel_press(number);
            } else {
               apply_card_press(number);
            }
         },
      }
   }
}
