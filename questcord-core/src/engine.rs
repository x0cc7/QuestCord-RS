
use crate::{
   config::Config,
   json::Json,
   model::{
      Quest,
      TaskKind,
   },
};

pub const MAX_ATTEMPTS: u32 = 3;

pub const ENROLL_LOCATION: u32 = 11;

pub const VIDEO_SPEED_SECONDS: u32 = 7;

pub const VIDEO_MAX_FUTURE_SECONDS: u64 = 10;

pub const PLAY_HEARTBEAT_MS: u64 = 20_000;

pub const PLAY_GRACE_MS: u64 = 3 * 60_000;

pub const PLAY_STALL_MS: u64 = 5 * 60_000;

pub const CAPTCHA_PAUSE_MS: u64 = 5 * 60_000;

pub const CLAIM_RETRY_MS: u64 = 3_000;

pub const CLAIM_RETRY_PAUSE_MS: u64 = 30_000;

pub const CLAIM_SPACING_MS: u64 = 45_000;

pub const CLAIM_REJECT_SPACING_MS: u64 = 60_000;

pub const ENROLL_RETRY_BASE_MS: u64 = 2_000;

pub const ENROLL_RETRY_MAX_MS: u64 = 30_000;

pub const ENROLL_SPACING_MS: u64 = 8_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
   Paused,
   Accepting,
   Running,
   Waiting,
   Completed,
   Claimed,
   Failed,
}

impl Phase {
   #[must_use]
   pub const fn label(self) -> &'static str {
      match self {
         Self::Paused => "Paused",
         Self::Accepting => "Accepting…",
         Self::Running => "Running",
         Self::Waiting => "Waiting",
         Self::Completed => "Completed",
         Self::Claimed => "Claimed",
         Self::Failed => "Failed",
      }
   }

   #[must_use]
   const fn key(self) -> &'static str {
      match self {
         Self::Paused => "paused",
         Self::Accepting => "accepting",
         Self::Running => "running",
         Self::Waiting => "waiting",
         Self::Completed => "completed",
         Self::Claimed => "claimed",
         Self::Failed => "failed",
      }
   }

   fn parse(key: &str) -> Option<Self> {
      Some(match key {
         "paused" => Self::Paused,
         "accepting" => Self::Accepting,
         "running" => Self::Running,
         "waiting" => Self::Waiting,
         "completed" => Self::Completed,
         "claimed" => Self::Claimed,
         "failed" => Self::Failed,
         _ => return None,
      })
   }

   #[must_use]
   pub const fn terminal(self) -> bool {
      matches!(self, Self::Claimed | Self::Failed)
   }

   #[must_use]
   pub const fn active(self) -> bool {
      matches!(self, Self::Accepting | Self::Running | Self::Waiting)
   }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAction {
   StartQuestFirst,
   AutoComplete,
   QueueIt,
   Unsupported,
}

impl CardAction {
   #[must_use]
   pub const fn label(self) -> &'static str {
      match self {
         Self::StartQuestFirst => "Start quest first",
         Self::AutoComplete => "Auto complete",
         Self::QueueIt => "Queue it",
         Self::Unsupported => "Unsupported",
      }
   }

   #[must_use]
   pub const fn enabled(self) -> bool {
      matches!(self, Self::AutoComplete | Self::QueueIt)
   }
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueueItem {
   pub quest_id: String,
   pub phase: Phase,
   pub percent: u32,
   pub detail: String,
   pub timestamp_sent: u32,
   pub next_at_ms: u64,
   pub started_ms: u64,
   pub last_advance_ms: u64,
   pub terminal_sent: bool,
   pub attempt_count: u32,
   pub claim_attempts: u32,
   pub claim_location: Option<u32>,
   pub enroll_in_flight: bool,
   pub enroll_attempts: u32,
}

impl QueueItem {
   #[must_use]
   pub fn new(quest_id: &str) -> Self {
      Self {
         quest_id: quest_id.to_owned(),
         phase: Phase::Paused,
         percent: 0,
         detail: String::new(),
         timestamp_sent: 0,
         next_at_ms: 0,
         started_ms: 0,
         last_advance_ms: 0,
         terminal_sent: false,
         attempt_count: 0,
         claim_attempts: 0,
         claim_location: None,
         enroll_in_flight: false,
         enroll_attempts: 0,
      }
   }

   #[must_use]
   pub fn status(&self) -> String {
      match self.phase {
         Phase::Running => format!("Running {}%", self.percent),
         other => other.label().to_owned(),
      }
   }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
   Enroll {
      quest_id:               String,
      traffic_metadata_raw:   Option<String>,
      traffic_metadata_sealed: Option<String>,
   },
   VideoProgress { quest_id: String, timestamp: u32 },
   GameHeartbeat {
      quest_id:       String,
      application_id: String,
      terminal:       bool,
   },
   ActivityHeartbeat {
      quest_id:   String,
      stream_key: String,
      terminal:   bool,
   },
   ListChannels,
   Claim {
      quest_id:                String,
      traffic_metadata_sealed: Option<String>,
      platform:                u32,
      location:                u32,
   },
}

impl Op {
   #[must_use]
   pub fn quest_id(&self) -> &str {
      match self {
         Self::Enroll { quest_id, .. }
         | Self::VideoProgress { quest_id, .. }
         | Self::GameHeartbeat { quest_id, .. }
         | Self::ActivityHeartbeat { quest_id, .. }
         | Self::Claim { quest_id, .. } => quest_id,
         Self::ListChannels => "",
      }
   }

   #[must_use]
   pub const fn label(&self) -> &'static str {
      match self {
         Self::Enroll { .. } => "enroll",
         Self::VideoProgress { .. } => "progress",
         Self::GameHeartbeat { .. } | Self::ActivityHeartbeat { .. } => "heartbeat",
         Self::ListChannels => "channels",
         Self::Claim { .. } => "claim",
      }
   }

   #[must_use]
   pub const fn is_read(&self) -> bool {
      matches!(self, Self::ListChannels)
   }

   #[must_use]
   pub fn path(&self) -> String {
      match self {
         Self::Enroll { quest_id, .. } => format!("/quests/{quest_id}/enroll"),
         Self::VideoProgress { quest_id, .. } => format!("/quests/{quest_id}/video-progress"),
         Self::GameHeartbeat { quest_id, .. } | Self::ActivityHeartbeat { quest_id, .. } => {
            format!("/quests/{quest_id}/heartbeat")
         },
         Self::ListChannels => "/users/@me/channels".to_owned(),
         Self::Claim { quest_id, .. } => format!("/quests/{quest_id}/claim-reward"),
      }
   }

   #[must_use]
   pub fn body(&self) -> Option<String> {
      match self {
         Self::Enroll {
            traffic_metadata_raw,
            traffic_metadata_sealed,
            ..
         } => Some(format!(
            "{{\"location\":{ENROLL_LOCATION},\"is_targeted\":false,\"metadata_sealed\":null,\
             \"traffic_metadata_raw\":{},\"traffic_metadata_sealed\":{}}}",
            traffic_metadata_raw.as_deref().unwrap_or("null"),
            traffic_metadata_sealed.as_deref().unwrap_or("null")
         )),
         Self::VideoProgress { timestamp, .. } => Some(format!("{{\"timestamp\":{timestamp}}}")),
         Self::GameHeartbeat {
            application_id,
            terminal,
            ..
         } => Some(format!(
            "{{\"application_id\":{},\"terminal\":{terminal}}}",
            json_string(application_id)
         )),
         Self::ActivityHeartbeat {
            stream_key,
            terminal,
            ..
         } => Some(format!(
            "{{\"stream_key\":{},\"terminal\":{terminal}}}",
            json_string(stream_key)
         )),
         Self::Claim {
            traffic_metadata_sealed,
            platform,
            location,
            ..
         } => Some(format!(
            "{{\"platform\":{platform},\"location\":{location},\
             \"is_targeted\":false,\"metadata_sealed\":null,\"traffic_metadata_sealed\":{}}}",
            traffic_metadata_sealed.as_deref().unwrap_or("null")
         )),
         Self::ListChannels => None,
      }
   }

   #[must_use]
   pub fn describe(&self) -> String {
      match self {
         Self::Enroll { quest_id, .. } => format!("Enrolling in quest {quest_id}"),
         Self::VideoProgress { quest_id, timestamp } => {
            format!("Reporting {timestamp}s of video progress for quest {quest_id}")
         },
         Self::GameHeartbeat {
            quest_id, terminal, ..
         } => format!(
            "{} game heartbeat for quest {quest_id}",
            if *terminal { "Closing" } else { "Sending" }
         ),
         Self::ActivityHeartbeat {
            quest_id, terminal, ..
         } => format!(
            "{} activity heartbeat for quest {quest_id}",
            if *terminal { "Closing" } else { "Sending" }
         ),
         Self::ListChannels => "Looking for a channel to run the activity in".to_owned(),
         Self::Claim { quest_id, .. } => format!("Claiming reward for quest {quest_id}"),
      }
   }
}

fn enroll_backoff_ms(attempts: u32) -> u64 {
   let shift = attempts.saturating_sub(1).min(4);
   ENROLL_RETRY_BASE_MS
      .saturating_mul(1 << shift)
      .min(ENROLL_RETRY_MAX_MS)
}

fn json_string(text: &str) -> String {
   let mut out = String::with_capacity(text.len() + 2);
   out.push('"');
   for ch in text.chars() {
      match ch {
         '"' => out.push_str("\\\""),
         '\\' => out.push_str("\\\\"),
         '\n' => out.push_str("\\n"),
         '\r' => out.push_str("\\r"),
         '\t' => out.push_str("\\t"),
         c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
         c => out.push(c),
      }
   }
   out.push('"');
   out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpOutcome {
   Ok,
   Status {
      code:           u16,
      retry_after_ms: Option<u64>,
      message:        Option<String>,
   },
   Rejected {
      code:    u32,
      message: String,
   },
   Network(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
   Info(String),
   Toast(String),
   Notify { title: String, body: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
   pub quest_id: String,
   pub name: String,
   pub at_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
   pub running: bool,
   pub auto_claim: bool,
   pub items: Vec<QueueItem>,
   pub last_error: Option<String>,
   pub history: Vec<HistoryEntry>,
   pub activity_channel: Option<String>,
   claim_gate_ms: u64,
   enroll_gate_ms: u64,
}

impl Default for Engine {
   fn default() -> Self {
      Self {
         running: false,
         auto_claim: false,
         items: Vec::new(),
         last_error: None,
         history: Vec::new(),
         activity_channel: None,
         claim_gate_ms: 0,
         enroll_gate_ms: 0,
      }
   }
}

impl Engine {
   pub fn toggle_auto_claim(&mut self) -> bool {
      self.auto_claim = !self.auto_claim;
      if self.auto_claim {
         for item in &mut self.items {
            if item.phase == Phase::Completed && item.claim_location.is_none() {
               item.claim_attempts = 0;
               item.next_at_ms = 0;
               item.detail = "Claiming reward…".to_owned();
            }
         }
      }
      self.auto_claim
   }

   pub fn set_activity_channel(&mut self, channel: Option<String>) {
      self.activity_channel = channel;
   }
   pub fn add(&mut self, quest_id: &str) -> bool {
      if self.items.iter().any(|item| item.quest_id == quest_id) {
         return false;
      }
      self.items.push(QueueItem::new(quest_id));
      true
   }

   pub fn remove(&mut self, quest_id: &str) -> bool {
      let before = self.items.len();
      self.items.retain(|item| item.quest_id != quest_id);
      before != self.items.len()
   }

   #[must_use]
   pub fn contains(&self, quest_id: &str) -> bool {
      self.items.iter().any(|item| item.quest_id == quest_id)
   }

   #[must_use]
   pub fn card_action(&self, quest: &Quest, quests: &[Quest], cfg: &Config) -> CardAction {
      if !quest.spoofable() {
         return CardAction::Unsupported;
      }
      if !quest.enrolled {
         return CardAction::StartQuestFirst;
      }
      if self
         .items
         .iter()
         .any(|item| item.quest_id == quest.id && item.phase.active())
      {
         return CardAction::AutoComplete;
      }
      let watch = quest.task.is_watch();
      let free = !self.running
         || self.count_active_of_kind(quests, watch)
            < if watch { cfg.video_slots() } else { cfg.game_slots() };
      if free {
         CardAction::AutoComplete
      } else {
         CardAction::QueueIt
      }
   }

   pub fn start(&mut self, now_ms: u64) {
      self.running = true;
      self.last_error = None;
      for item in &mut self.items {
         if item.phase == Phase::Claimed {
            continue;
         }
         if item.phase == Phase::Completed {
            if self.auto_claim && item.detail == "Claim in Discord" {
               continue;
            }
            item.claim_attempts = 0;
            item.claim_location = None;
            item.next_at_ms = now_ms;
            item.detail = "Claiming reward…".to_owned();
            continue;
         }
         if item.phase == Phase::Failed {
            item.phase = Phase::Paused;
            item.attempt_count = 0;
            item.claim_attempts = 0;
            item.claim_location = None;
            item.enroll_attempts = 0;
         }
         item.next_at_ms = now_ms;
         item.enroll_in_flight = false;
         item.terminal_sent = false;
      }
   }

   pub fn stop(&mut self) {
      self.running = false;
      for item in &mut self.items {
         if item.phase.active() {
            item.phase = Phase::Paused;
         }
         item.enroll_in_flight = false;
         item.terminal_sent = false;
      }
   }

   pub fn reset_failed(&mut self) {
      for item in &mut self.items {
         if item.phase == Phase::Failed {
            item.phase = Phase::Paused;
            item.attempt_count = 0;
            item.claim_attempts = 0;
            item.claim_location = None;
            item.enroll_attempts = 0;
            item.terminal_sent = false;
            item.next_at_ms = 0;
            item.detail.clear();
         }
      }
      self.last_error = None;
   }

   pub fn clear_failed(&mut self) {
      self.items.retain(|item| item.phase != Phase::Failed);
      self.last_error = None;
   }

   #[must_use]
   pub fn has_failed(&self) -> bool {
      self.items.iter().any(|item| item.phase == Phase::Failed)
   }

   pub fn on_captcha(&mut self, quest_id: &str, now_ms: u64) -> Vec<Event> {
      let Some(item) = self.find_mut(quest_id) else {
         return Vec::new();
      };
      item.enroll_in_flight = false;
      item.claim_attempts = 0;
      item.claim_location = None;
      item.attempt_count = 0;
      if item.phase == Phase::Failed {
         item.phase = Phase::Paused;
      }
      item.next_at_ms = now_ms.saturating_add(CAPTCHA_PAUSE_MS);
      item.detail = "Captcha: waiting 5 minutes".to_owned();
      vec![Event::Info("Captcha required, waiting 5 minutes".to_owned())]
   }

   #[must_use]
   pub fn pending_count(&self) -> usize {
      self.items
         .iter()
         .filter(|item| !item.phase.terminal())
         .count()
   }

   #[must_use]
   pub fn running_count(&self) -> usize {
      self.items.iter().filter(|i| i.phase.active()).count()
   }

   #[must_use]
   pub fn to_accept_count(&self) -> usize {
      self
         .items
         .iter()
         .filter(|item| matches!(item.phase, Phase::Paused | Phase::Accepting))
         .count()
   }

   #[must_use]
   pub fn has_work(&self) -> bool {
      self
         .items
         .iter()
         .any(|item| !matches!(item.phase, Phase::Claimed | Phase::Failed | Phase::Completed))
   }

   #[must_use]
   pub fn active(&self) -> Option<&QueueItem> {
      self.items.iter().find(|item| item.phase.active())
   }

   #[must_use]
   pub fn active_index(&self) -> Option<usize> {
      self.items.iter().position(|item| item.phase.active())
   }

   fn find(&self, quest_id: &str) -> Option<&QueueItem> {
      self.items.iter().find(|item| item.quest_id == quest_id)
   }

   fn find_mut(&mut self, quest_id: &str) -> Option<&mut QueueItem> {
      self.items.iter_mut().find(|item| item.quest_id == quest_id)
   }

   fn count_active_of_kind(&self, quests: &[Quest], watch: bool) -> usize {
      self.items
         .iter()
         .filter(|item| {
            if !item.phase.active() {
               return false;
            }
            quests
               .iter()
               .find(|quest| quest.id == item.quest_id)
               .is_some_and(|quest| quest.task.is_watch() == watch)
         })
         .count()
   }

   fn heartbeat_stalled(&self, index: usize, now_ms: u64) -> bool {
      let item = &self.items[index];
      if item.terminal_sent {
         return false;
      }
      let window = if item.timestamp_sent > 0 {
         PLAY_STALL_MS
      } else {
         PLAY_GRACE_MS
      };
      now_ms.saturating_sub(item.last_advance_ms) > window
   }

   pub fn sync(&mut self, quests: &[Quest], cfg: &Config, now_ms: u64) -> Vec<Event> {
      let mut events = Vec::new();
      let mut claimed_now = Vec::new();
      let mut completed_now = Vec::new();
      let mut expired = Vec::new();
      let running = self.running;

      for item in &mut self.items {
         let Some(quest) = quests.iter().find(|quest| quest.id == item.quest_id) else {
            if item.phase != Phase::Claimed && item.phase != Phase::Failed {
               expired.push(item.quest_id.clone());
            }
            continue;
         };

         if item.phase == Phase::Claimed {
            if quest.claimed {
               continue;
            }
            item.phase = if quest.completed { Phase::Completed } else { Phase::Paused };
            item.claim_attempts = 0;
            item.claim_location = None;
            item.next_at_ms = now_ms.saturating_add(CLAIM_RETRY_MS);
            item.detail = "Reward claim not confirmed".to_owned();
            continue;
         }

         if item.phase == Phase::Failed && !quest.claimed {
            continue;
         }

         if quest.expired(now_ms) && !quest.claimed {
            expired.push(item.quest_id.clone());
            continue;
         }

         if quest.claimed {
            let was_claimed = item.phase == Phase::Claimed;
            item.phase = Phase::Claimed;
            item.percent = 100;
            item.detail = "Reward claimed".to_owned();
            item.enroll_in_flight = false;
            if !was_claimed {
               claimed_now.push(quest.clone());
            }
            continue;
         }

         let progress_done = quest.required_seconds > 0
            && quest.progress >= f64::from(quest.required_seconds);
         if quest.completed || progress_done {
            if !matches!(item.phase, Phase::Completed | Phase::Claimed) {
               completed_now.push(quest.clone());
               item.percent = 100;
               item.phase = Phase::Completed;
               item.enroll_in_flight = false;
               item.next_at_ms = now_ms;
               item.claim_attempts = 0;
               item.claim_location = None;
               item.detail = "Claiming reward…".to_owned();
            } else {
               item.percent = 100;
            }
            continue;
         }

         if quest.enrolled {
            item.percent = quest.percent_at(now_ms, false, None);
            item.enroll_in_flight = false;
            item.enroll_attempts = 0;
            if item.phase == Phase::Paused {
               if !running || now_ms < item.next_at_ms {
                  continue;
               }
               item.phase = Phase::Running;
               item.detail.clear();
            }
            if quest.spoofable() {
               let was_accepting = item.phase == Phase::Accepting;
               if !matches!(item.phase, Phase::Accepting | Phase::Running) {
                  item.phase = Phase::Running;
               }
               #[expect(
                  clippy::cast_possible_truncation,
                  clippy::cast_sign_loss,
                  reason = "progress is a non-negative second count"
               )]
               let progress = quest.progress.floor().clamp(0.0, f64::from(u32::MAX)) as u32;
               if progress > item.timestamp_sent {
                  item.timestamp_sent = progress;
                  item.last_advance_ms = now_ms;
               }

               if was_accepting || item.phase == Phase::Accepting {
                  item.phase = Phase::Running;
                  item.next_at_ms = now_ms;
                  item.started_ms = now_ms;
                  item.last_advance_ms = now_ms;
               }
               item.detail = match quest.task {
                  crate::model::TaskKind::Watch => format!("Spoofing video for {}", quest.name),
                  crate::model::TaskKind::Activity => format!("Completing: {}", quest.name),
                  _ => format!("Sending game heartbeats for {}", quest.name),
               };
            } else {
               item.phase = Phase::Waiting;
               item.detail = "Waiting for task completion".to_owned();
            }
         } else if item.phase == Phase::Accepting && !item.enroll_in_flight {
         } else if item.phase == Phase::Paused {
            item.detail.clear();
         }
      }

      if !expired.is_empty() {
         self.items.retain(|item| !expired.contains(&item.quest_id));
      }

      for quest in &claimed_now {
         if !self.history.iter().any(|entry| entry.quest_id == quest.id) {
            self.history.push(HistoryEntry {
               quest_id: quest.id.clone(),
               name: quest.name.clone(),
               at_ms: now_ms,
            });
         }
      }
      if self.history.len() > 200 {
         let extra = self.history.len() - 200;
         self.history.drain(0..extra);
      }

      if cfg.show_notifications {
         for quest in completed_now {
            events.push(Event::Notify {
               title: "Quest ready to claim".to_owned(),
               body: format!("{}: {}", quest.name, quest.reward),
            });
         }
         for quest in claimed_now {
            events.push(Event::Notify {
               title: "Quest claimed".to_owned(),
               body: format!("{}: {}", quest.name, quest.reward),
            });
         }
      }

      events
   }

   pub fn plan(&mut self, quests: &[Quest], cfg: &Config, now_ms: u64) -> Option<Op> {
      let running = self.running;

      let mut order: Vec<usize> = (0..self.items.len()).collect();
      let rank = |index: usize| -> u8 {
         let quest = quests
            .iter()
            .find(|quest| quest.id == self.items[index].quest_id);
         if quest.is_some_and(|quest| quest.completed) {
            return 0;
         }
         let watch = quest.is_some_and(|quest| quest.task.is_watch());
         match cfg.queue_preference.as_str() {
            "videos" => 1 + u8::from(!watch),
            "games" => 1 + u8::from(watch),
            _ => 1,
         }
      };
      order.sort_by_key(|&index| rank(index));

      for index in order {
         let item = &self.items[index];
         if item.phase.terminal() {
            continue;
         }
         let Some(quest) = quests.iter().find(|quest| quest.id == item.quest_id) else {
            continue;
         };
         if quest.expired(now_ms) {
            continue;
         }

         if quest.completed {
            if !self.items[index].terminal_sent
               && self.items[index].started_ms > 0
               && matches!(quest.task, TaskKind::Play | TaskKind::Activity)
            {
               let channel = self.activity_channel.clone();
               if quest.task != TaskKind::Activity || channel.is_some() {
                  let item = &mut self.items[index];
                  item.terminal_sent = true;
                  item.next_at_ms = now_ms.saturating_add(10_000);
                  item.detail = "Closing the heartbeat session".to_owned();
                  return Some(match quest.task {
                     TaskKind::Activity => Op::ActivityHeartbeat {
                        quest_id:   item.quest_id.clone(),
                        stream_key: format!("call:{}:1", channel.unwrap_or_default()),
                        terminal:   true,
                     },
                     _ => Op::GameHeartbeat {
                        quest_id:       item.quest_id.clone(),
                        application_id: quest.application_id.clone(),
                        terminal:       true,
                     },
                  });
               }
            }
            let auto = running && self.auto_claim;
            let gate = self.claim_gate_ms;
            let item = &mut self.items[index];
            if auto
               && item.claim_attempts < MAX_ATTEMPTS
               && now_ms >= item.next_at_ms
               && now_ms >= gate
            {
               item.claim_attempts += 1;
               item.next_at_ms = now_ms.saturating_add(5_000);
               item.detail = "Claiming reward…".to_owned();
               return Some(Op::Claim {
                  quest_id:                item.quest_id.clone(),
                  traffic_metadata_sealed: quest.traffic_metadata_sealed.clone(),
                  platform:                quest.claim_platform,
                  location:                item.claim_location.unwrap_or(quest.claim_location),
               });
            } else if auto && item.claim_attempts >= MAX_ATTEMPTS {
               if item.detail != "Claim in Discord" {
                  item.detail = "Could not claim the reward automatically".to_owned();
               }
            } else if !auto && item.phase == Phase::Completed && item.claim_location.is_none() {
               item.detail.clear();
            }
            continue;
         }

         if !running {
            continue;
         }

         if !quest.enrolled {
            if now_ms < self.enroll_gate_ms {
               continue;
            }
            if item.phase == Phase::Accepting {
               if !item.enroll_in_flight && now_ms >= item.next_at_ms {
                  let item = &mut self.items[index];
                  item.enroll_in_flight = true;
                  return Some(Op::Enroll {
                     quest_id: item.quest_id.clone(),
                     traffic_metadata_raw: quest.traffic_metadata_raw.clone(),
                     traffic_metadata_sealed: quest.traffic_metadata_sealed.clone(),
                  });
               }
               continue;
            }
            if item.phase != Phase::Paused
               || item.enroll_in_flight
               || now_ms < item.next_at_ms
            {
               continue;
            }
            let watch = quest.task.is_watch();
            let slots = if watch {
               cfg.video_slots()
            } else {
               cfg.game_slots()
            };
            if self.count_active_of_kind(quests, watch) >= slots {
               continue;
            }
            let item = &mut self.items[index];
            item.enroll_in_flight = true;
            item.detail = "Accepting…".to_owned();
            return Some(Op::Enroll {
               quest_id: item.quest_id.clone(),
               traffic_metadata_raw: quest.traffic_metadata_raw.clone(),
               traffic_metadata_sealed: quest.traffic_metadata_sealed.clone(),
            });
         }

         if quest.spoofable() {
            let watch = quest.task.is_watch();
            if self.items[index].phase == Phase::Paused {
               let slots = if watch {
                  cfg.video_slots()
               } else {
                  cfg.game_slots()
               };
               if self.count_active_of_kind(quests, watch) >= slots {
                  continue;
               }
               let item = &mut self.items[index];
               item.phase = Phase::Running;
               item.next_at_ms = now_ms;
               item.started_ms = now_ms;
               item.last_advance_ms = now_ms;
               item.terminal_sent = false;
            }
            if now_ms < self.items[index].next_at_ms {
               continue;
            }

            match quest.task {
               TaskKind::Watch => {
                  let item = &mut self.items[index];
                  let required = quest.required_seconds;
                  if required == 0 || item.timestamp_sent >= required {
                     continue;
                  }
                  let cap = quest.enrolled_at_ms.map_or(u64::MAX, |enrolled| {
                     now_ms.saturating_sub(enrolled) / 1000 + VIDEO_MAX_FUTURE_SECONDS
                  });
                  let timestamp = item.timestamp_sent.saturating_add(VIDEO_SPEED_SECONDS).min(required);
                  if u64::from(timestamp) > cap {
                     continue;
                  }
                  item.phase = Phase::Running;
                  item.detail = format!("Spoofing video for {}", quest.name);
                  return Some(Op::VideoProgress {
                     quest_id: item.quest_id.clone(),
                     timestamp,
                  });
               },
               TaskKind::Play => {
                  if self.heartbeat_stalled(index, now_ms) {
                     let item = &mut self.items[index];
                     item.terminal_sent = true;
                     item.next_at_ms = now_ms.saturating_add(10_000);
                     item.detail = "Discord stopped counting progress".to_owned();
                     return Some(Op::GameHeartbeat {
                        quest_id:       item.quest_id.clone(),
                        application_id: quest.application_id.clone(),
                        terminal:       true,
                     });
                  }
                  let item = &mut self.items[index];
                  item.phase = Phase::Running;
                  item.detail = format!("Sending game heartbeats for {}", quest.name);
                  return Some(Op::GameHeartbeat {
                     quest_id:       item.quest_id.clone(),
                     application_id: quest.application_id.clone(),
                     terminal:       false,
                  });
               },
               TaskKind::Activity => {
                  let Some(channel) = self.activity_channel.clone() else {
                     self.items[index].next_at_ms = now_ms.saturating_add(2_000);
                     self.items[index].detail = "Looking for a channel...".to_owned();
                     return Some(Op::ListChannels);
                  };
                  let stream_key = format!("call:{channel}:1");
                  let reached_target = quest.required_seconds > 0
                     && quest.progress >= f64::from(quest.required_seconds);
                  if reached_target || self.heartbeat_stalled(index, now_ms) {
                     let item = &mut self.items[index];
                     item.terminal_sent = true;
                     item.next_at_ms = now_ms.saturating_add(10_000);
                     item.detail = if reached_target {
                        "Closing the activity session".to_owned()
                     } else {
                        "Discord stopped counting progress".to_owned()
                     };
                     return Some(Op::ActivityHeartbeat {
                        quest_id: item.quest_id.clone(),
                        stream_key,
                        terminal: true,
                     });
                  }
                  let item = &mut self.items[index];
                  item.phase = Phase::Running;
                  item.detail = format!("Completing: {}", quest.name);
                  return Some(Op::ActivityHeartbeat {
                     quest_id: item.quest_id.clone(),
                     stream_key,
                     terminal: false,
                  });
               },
               TaskKind::Stream | TaskKind::Unknown => {},
            }
         }
      }

      None
   }

   pub fn on_result(
      &mut self,
      op: &Op,
      outcome: &HttpOutcome,
      quests: &[Quest],
      cfg: &Config,
      now_ms: u64,
   ) -> Vec<Event> {
      let mut events = Vec::new();
      let heartbeat = u64::from(cfg.heartbeat_ms());
      let mut drop_item = false;
      let mut enroll_paced = false;
      let mut claimed_name: Option<String> = None;
      let Some(item) = self.find_mut(op.quest_id()) else {
         return events;
      };
      let quest_name = quests
         .iter()
         .find(|quest| quest.id == item.quest_id)
         .map_or_else(|| item.quest_id.clone(), |quest| quest.name.clone());

      match outcome {
         HttpOutcome::Ok => {
            item.attempt_count = 0;
            match op {
               Op::Enroll { .. } => {
                  item.enroll_in_flight = false;
                  item.phase = Phase::Accepting;
                  item.detail = "Accepting…".to_owned();
                  item.enroll_attempts = item.enroll_attempts.saturating_add(1);
                  item.next_at_ms = now_ms
                     .saturating_add(enroll_backoff_ms(item.enroll_attempts));
                  enroll_paced = true;
               },
               Op::VideoProgress { timestamp, .. } => {
                  item.timestamp_sent = *timestamp;
                  item.phase = Phase::Running;
                  if let Some(quest) = quests.iter().find(|quest| quest.id == item.quest_id) {
                     item.percent = quest.percent_at(
                        now_ms,
                        false,
                        Some(f64::from(*timestamp)),
                     );
                  }
                  item.detail = format!("Spoofing video for {quest_name}");
                  item.next_at_ms = now_ms.saturating_add(1_000);
               },
               Op::Claim { .. } => {
                  item.phase = Phase::Claimed;
                  item.percent = 100;
                  item.detail = "Reward claimed".to_owned();
                  item.claim_location = None;
                  item.next_at_ms = u64::MAX;
                  self.claim_gate_ms = now_ms.saturating_add(CLAIM_SPACING_MS);
                  claimed_name = Some(quest_name.clone());
               },
               Op::GameHeartbeat { terminal, .. } | Op::ActivityHeartbeat { terminal, .. } => {
                  if *terminal {
                     let finished = quests
                        .iter()
                        .find(|quest| quest.id == item.quest_id)
                        .is_some_and(|quest| {
                           quest.completed
                              || quest.claimed
                              || (quest.required_seconds > 0
                                 && quest.progress >= f64::from(quest.required_seconds))
                        });
                     if finished {
                        item.next_at_ms = now_ms.saturating_add(2_000);
                     } else {
                        item.terminal_sent = false;
                        item.phase = Phase::Failed;
                        item.detail = "Discord stopped counting progress".to_owned();
                        self.last_error =
                           Some(format!("{quest_name}: Discord stopped counting progress"));
                        events.push(Event::Toast(format!(
                           "{quest_name}: Discord stopped counting progress"
                        )));
                     }
                  } else {
                     let wait = if matches!(op, Op::GameHeartbeat { .. }) {
                        PLAY_HEARTBEAT_MS
                     } else {
                        heartbeat
                     };
                     item.next_at_ms = now_ms.saturating_add(wait);
                  }
               },
               Op::ListChannels => {},
            }
         },
         HttpOutcome::Status { code, retry_after_ms, message } => {
            item.enroll_in_flight = false;
            item.terminal_sent = false;
            if *code == 429 {
               let wait = if matches!(op, Op::Claim { .. }) {
                  retry_after_ms.unwrap_or(5_000).max(5_000)
               } else {
                  retry_after_ms.unwrap_or(5_000).max(1_000)
               };
               let enroll_attempts = if matches!(op, Op::Enroll { .. }) {
                  let next = item.enroll_attempts.saturating_add(1);
                  item.enroll_attempts = next;
                  Some(next)
               } else {
                  None
               };
               item.next_at_ms = now_ms.saturating_add(wait);
               if let Some(attempts) = enroll_attempts {
                  let gate_wait = retry_after_ms
                     .unwrap_or(5_000)
                     .max(enroll_backoff_ms(attempts));
                  self.enroll_gate_ms = self.enroll_gate_ms.max(now_ms.saturating_add(gate_wait));
               }
               if matches!(op, Op::Claim { .. }) {
                  self.claim_gate_ms = self.claim_gate_ms.max(now_ms.saturating_add(wait));
               }
               events.push(Event::Info(format!(
                  "Rate limited by Discord, waiting {}s",
                  wait.div_ceil(1000)
               )));
            } else if *code == 404 {
               drop_item = true;
               self.last_error = Some(format!("{quest_name}: quest is no longer available"));
               events.push(Event::Info(format!("{quest_name}: quest is no longer available")));
            } else if matches!(op, Op::Claim { .. }) {
               item.terminal_sent = true;
               let reason = message
                  .as_deref()
                  .filter(|text| !text.is_empty())
                  .map_or_else(String::new, |text| format!(": {text}"));
               if item.claim_attempts >= MAX_ATTEMPTS {
                  item.claim_attempts = 0;
                  item.next_at_ms = now_ms.saturating_add(CLAIM_RETRY_PAUSE_MS);
                  item.detail = format!("Claim failed, retrying in 30s ({code}{reason})");
                  self.last_error =
                     Some(format!("{quest_name}: claim failed: HTTP {code}{reason}"));
                  events.push(Event::Info(format!(
                     "{quest_name}: claim failed, will retry in 30s"
                  )));
               } else {
                  item.next_at_ms = now_ms.saturating_add(CLAIM_RETRY_MS);
                  item.detail = "Claim not confirmed, retrying".to_owned();
                  events.push(Event::Info(format!(
                     "{quest_name}: HTTP {code}, retrying claim"
                  )));
               }
            } else {
               item.attempt_count += 1;
               let permanent = matches!(code, 400 | 401 | 403 | 404 | 409);
               let what = op.label();
               if permanent || item.attempt_count >= MAX_ATTEMPTS {
                  let reason = message
                     .as_deref()
                     .filter(|text| !text.is_empty())
                     .map_or_else(String::new, |text| format!(": {text}"));
                  item.phase = Phase::Failed;
                  item.detail = format!("{what} failed: HTTP {code}{reason}");
                  self.last_error =
                     Some(format!("{quest_name}: {what} failed: HTTP {code}{reason}"));
                  events.push(Event::Toast(format!(
                     "{quest_name}: {what} failed: HTTP {code}{reason}"
                  )));
               } else {
                  item.next_at_ms = now_ms.saturating_add(3_000 * u64::from(item.attempt_count));
                  events.push(Event::Info(format!(
                     "{quest_name}: HTTP {code}, retrying"
                  )));
               }
            }
         },
         HttpOutcome::Rejected { code, message } => {
            item.enroll_in_flight = false;
            item.terminal_sent = true;
            if *code == 26_0010 && matches!(op, Op::Claim { .. }) {
               if item.phase != Phase::Claimed {
                  claimed_name = Some(quest_name.clone());
               }
               item.phase = Phase::Claimed;
               item.percent = 100;
               item.detail = "Reward claimed".to_owned();
               item.claim_attempts = 0;
               item.claim_location = None;
               item.next_at_ms = u64::MAX;
               self.claim_gate_ms = now_ms.saturating_add(CLAIM_SPACING_MS);
            } else if let Op::Claim { location, .. } = op
               && *code == 10_008
               && item.claim_location.is_none()
            {
               item.claim_location = Some(if *location == 25 { 11 } else { 25 });
               item.claim_attempts = 1;
               item.next_at_ms = now_ms.saturating_add(CLAIM_REJECT_SPACING_MS);
               item.detail = "Claim rejected, trying alternate route".to_owned();
               self.claim_gate_ms = now_ms.saturating_add(CLAIM_REJECT_SPACING_MS);
               self.last_error = Some(format!("{quest_name}: claim rejected ({code}: {message})"));
               events.push(Event::Info(format!(
                  "{quest_name}: claim rejected ({code}: {message}), trying alternate route"
               )));
            } else if matches!(op, Op::Claim { .. }) {
               item.claim_attempts = MAX_ATTEMPTS;
               item.claim_location = None;
               item.next_at_ms = u64::MAX;
               item.detail = "Claim in Discord".to_owned();
               self.claim_gate_ms = now_ms.saturating_add(CLAIM_REJECT_SPACING_MS);
               self.last_error = Some(format!("{quest_name}: claim in Discord ({code}: {message})"));
               events.push(Event::Info(format!(
                  "{quest_name}: claim in Discord ({code}: {message})"
               )));
               drop_item = true;
            } else {
               item.attempt_count += 1;
               item.next_at_ms = now_ms.saturating_add(CLAIM_RETRY_MS);
               self.last_error = Some(format!("{quest_name}: rejected ({code}: {message})"));
            }
         },
         HttpOutcome::Network(message) => {
            item.enroll_in_flight = false;
            if matches!(op, Op::Claim { .. }) {
               item.terminal_sent = true;
               if item.claim_attempts >= MAX_ATTEMPTS {
                  item.claim_attempts = 0;
                  let next = now_ms.saturating_add(CLAIM_RETRY_PAUSE_MS);
                  item.next_at_ms = next;
                  item.detail = format!("Claim failed, retrying in 30s ({message})");
                  self.last_error = Some(format!("{quest_name}: claim failed: {message}"));
                  events.push(Event::Info(format!(
                     "{quest_name}: claim failed, will retry in 30s"
                  )));
                  self.claim_gate_ms = self.claim_gate_ms.max(next);
               } else {
                  let next = now_ms.saturating_add(CLAIM_RETRY_MS);
                  item.next_at_ms = next;
                  item.detail = "Claim not confirmed, retrying".to_owned();
                  events.push(Event::Info(format!(
                     "{quest_name}: claim failed, retrying"
                  )));
                  self.claim_gate_ms = self.claim_gate_ms.max(next);
               }
            } else {
               item.terminal_sent = false;
               item.attempt_count += 1;
               if item.attempt_count >= MAX_ATTEMPTS {
                  item.phase = Phase::Failed;
                  item.detail = "Network error".to_owned();
                  self.last_error = Some(format!("{quest_name}: {message}"));
                  events.push(Event::Toast(format!("{quest_name} failed: network error")));
               } else {
                  item.next_at_ms = now_ms.saturating_add(2_000 * u64::from(item.attempt_count));
               }
            }
         },
      }

      if enroll_paced {
         self.enroll_gate_ms = self.enroll_gate_ms.max(now_ms.saturating_add(ENROLL_SPACING_MS));
      }

      if let Some(name) = claimed_name {
         if self.history.len() >= 200 {
            self.history.remove(0);
         }
         if !self.history.iter().any(|entry| entry.quest_id == op.quest_id()) {
            self.history.push(HistoryEntry {
               quest_id: op.quest_id().to_owned(),
               name: name.clone(),
               at_ms: now_ms,
            });
         }
         if cfg.show_notifications {
            events.push(Event::Notify {
               title: "Quest claimed".to_owned(),
               body:  format!("{name}: reward claimed"),
            });
         }
      }
      if drop_item {
         self.items.retain(|entry| entry.quest_id != op.quest_id());
      }
      events
   }

   #[must_use]
   pub fn to_json(&self) -> String {
      let items = self
         .items
         .iter()
         .map(|item| {
            Json::Obj(vec![
               ("quest_id".to_owned(), Json::Str(item.quest_id.clone())),
               ("phase".to_owned(), Json::Str(item.phase.key().to_owned())),
               ("percent".to_owned(), Json::Num(f64::from(item.percent))),
               (
                  "timestamp_sent".to_owned(),
                  Json::Num(f64::from(item.timestamp_sent)),
               ),
               ("detail".to_owned(), Json::Str(item.detail.clone())),
            ])
         })
         .collect();
      let history = self
         .history
         .iter()
         .map(|entry| {
            Json::Obj(vec![
               ("quest_id".to_owned(), Json::Str(entry.quest_id.clone())),
               ("name".to_owned(), Json::Str(entry.name.clone())),
               ("at_ms".to_owned(), Json::Num(entry.at_ms as f64)),
            ])
         })
         .collect();
      Json::Obj(vec![
         ("running".to_owned(), Json::Bool(self.running)),
         ("auto_claim".to_owned(), Json::Bool(self.auto_claim)),
         (
            "auto_claim_default_off".to_owned(),
            Json::Bool(true),
         ),
         ("items".to_owned(), Json::Arr(items)),
         ("history".to_owned(), Json::Arr(history)),
      ])
      .to_text()
   }

   #[must_use]
   pub fn from_json(text: &str) -> Option<Self> {
      let json = Json::parse(text)?;
      let running = json.get("running").and_then(Json::as_bool).unwrap_or(false);
      let auto_claim = if json
         .get("auto_claim_default_off")
         .and_then(Json::as_bool)
         .unwrap_or(false)
      {
         json.get("auto_claim")
            .and_then(Json::as_bool)
            .unwrap_or(false)
      } else {
         false
      };
      let mut items = Vec::new();
      for entry in json.get("items")?.items() {
         let quest_id = entry.get("quest_id")?.as_str()?.to_owned();
         let phase = entry
            .get("phase")
            .and_then(Json::as_str)
            .and_then(Phase::parse)
            .unwrap_or(Phase::Paused);
         #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a stored percentage from 0 to 100"
         )]
         let percent = entry
            .get("percent")
            .and_then(Json::as_f64)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0) as u32;
         #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a stored second count"
         )]
         let timestamp_sent = entry
            .get("timestamp_sent")
            .and_then(Json::as_f64)
            .unwrap_or(0.0)
            .max(0.0) as u32;
         let phase = if phase.active() {
            Phase::Paused
         } else {
            phase
         };
         if phase == Phase::Failed {
            continue;
         }
         let detail = entry
            .get("detail")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_owned();
         if phase == Phase::Completed
            && (detail == "Claim in Discord"
               || detail == "Could not claim the reward automatically"
               || detail.starts_with("Claim rejected"))
         {
            continue;
         }
         items.push(QueueItem {
            quest_id,
            phase,
            percent,
            detail,
            timestamp_sent,
            next_at_ms: 0,
            started_ms: 0,
            last_advance_ms: 0,
            terminal_sent: false,
            attempt_count: 0,
            claim_attempts: 0,
            claim_location: None,
            enroll_in_flight: false,
            enroll_attempts: 0,
         });
      }
      let mut history = Vec::new();
      if let Some(entries) = json.get("history") {
         for entry in entries.items() {
            let Some(quest_id) = entry.get("quest_id").and_then(Json::as_str) else {
               continue;
            };
            let name = entry
               .get("name")
               .and_then(Json::as_str)
               .unwrap_or("")
               .to_owned();
            #[expect(
               clippy::cast_possible_truncation,
               clippy::cast_sign_loss,
               reason = "a stored millisecond timestamp"
            )]
            let at_ms = entry.get("at_ms").and_then(Json::as_f64).unwrap_or(0.0).max(0.0) as u64;
            history.push(HistoryEntry {
               quest_id: quest_id.to_owned(),
               name,
               at_ms,
            });
         }
      }
      Some(Self {
         running,
         auto_claim,
         items,
         last_error: None,
         history,
         activity_channel: None,
         claim_gate_ms: 0,
         enroll_gate_ms: 0,
      })
   }

   #[must_use]
   pub fn item(&self, quest_id: &str) -> Option<&QueueItem> {
      self.find(quest_id)
   }
}
