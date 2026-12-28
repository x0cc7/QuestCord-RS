
use questcord_core::{
   Engine,
   Phase,
   Quest,
};
use crate::sunbird::plugin::{
   log::{
      self,
      Level,
   },
   ui::{
      Panel,
      PanelButton,
      PanelProgress,
      UserPanel,
      add_user_panel,
   },
};

pub(crate) const RETRY_TAG: u32 = 50_001;
pub(crate) const TOGGLE_TAG: u32 = 50_002;
pub(crate) const AUTO_CLAIM_TAG: u32 = 50_003;
const CANCEL_TAG: u32 = 50_000;

pub(crate) const fn owns(tag: u32) -> bool {
   tag == CANCEL_TAG || tag == RETRY_TAG || tag == TOGGLE_TAG || tag == AUTO_CLAIM_TAG
}

pub(crate) struct Live {
   panel:    Option<UserPanel>,
   last_key: Option<String>,
   disabled: bool,
}

impl Live {
   pub(crate) const fn new() -> Self {
      Self {
         panel:    None,
         last_key: None,
         disabled: false,
      }
   }

   pub(crate) fn sync(
      &mut self,
      engine: &Engine,
      quests: &[Quest],
      paused_focus: Option<&str>,
      now_ms: u64,
   ) {
      if self.disabled {
         return;
      }
      let current = build_panel(engine, quests, paused_focus, now_ms);
      let key = panel_key(current.as_ref());
      if self.last_key.as_deref() == Some(key.as_str()) {
         return;
      }
      if let Some(held) = self.panel.as_ref() {
         held.update(current.as_ref());
         self.last_key = Some(key);
         return;
      }
      match add_user_panel(current.as_ref()) {
         Ok(panel) => {
            self.panel = Some(panel);
            self.last_key = Some(key);
         },
         Err(err) => {
            self.disabled = true;
            log::write(
               Level::Info,
               &format!("Questcord: user panel unavailable: {}", err.name()),
            );
         },
      }
   }
}

fn panel_key(panel: Option<&Panel>) -> String {
   let Some(panel) = panel else {
      return String::new();
   };
   let mut key = format!("{}|{}", panel.title, panel.subtitle);
   if let Some(progress) = panel.progress.as_ref() {
      key.push_str(&format!(
         "|{}|{}|{}",
         progress.value, progress.start, progress.end
      ));
   }
   for button in &panel.buttons {
      key.push_str(&format!(
         "|{}:{}:{}",
         button.tag, button.label, button.active
      ));
   }
   key
}

fn pending(engine: &Engine, item: &questcord_core::QueueItem) -> bool {
   if item.phase.terminal() {
      return false;
   }
   if item.phase == Phase::Completed {
      return engine.running && engine.auto_claim;
   }
   if item.phase == Phase::Paused && item.percent >= 100 {
      return false;
   }
   true
}

pub(crate) fn focus_id<'a>(engine: &'a Engine, paused_focus: Option<&str>) -> Option<&'a str> {
   engine
      .active()
      .map(|item| item.quest_id.as_str())
      .or_else(|| {
         paused_focus.and_then(|id| {
            engine
               .items
               .iter()
               .find(|item| item.quest_id == id && pending(engine, item))
               .map(|item| item.quest_id.as_str())
         })
      })
      .or_else(|| {
         engine
            .items
            .iter()
            .find(|item| pending(engine, item))
            .map(|item| item.quest_id.as_str())
      })
}

fn active_phase(engine: &Engine, item: &questcord_core::QueueItem) -> String {
   if !engine.running {
      "Paused".to_owned()
   } else if item.phase == Phase::Paused {
      "Waiting".to_owned()
   } else {
      item.phase.label().to_owned()
   }
}

fn clip(text: &str, max: usize) -> String {
   if text.chars().count() <= max {
      return text.to_owned();
   }
   let mut out = String::new();
   for ch in text.chars().take(max.saturating_sub(1)) {
      out.push(ch);
   }
   out.push('…');
   out
}

fn clean_detail(detail: &str, name: &str) -> String {
   if detail.is_empty() {
      return String::new();
   }
   let completing = format!("Completing: {name}");
   if detail == completing {
      return "Finishing up".to_owned();
   }
   let suffix = format!(" for {name}");
   let base = detail.strip_suffix(&suffix).unwrap_or(detail);
   match base {
      "Sending game heartbeats" => "Sending heartbeats".to_owned(),
      "Waiting for task completion" => String::new(),
      "Closing the heartbeat session" => "Closing session".to_owned(),
      "Discord stopped counting progress" => "Discord stopped progress".to_owned(),
      "Could not claim the reward automatically" => "Claim failed".to_owned(),
      "Claiming reward…" => "Claiming reward".to_owned(),
      "Claim not confirmed, retrying" => "Claim retrying".to_owned(),
      "Claim in Discord" => "Claim in Discord".to_owned(),
      "Claim rejected, trying alternate route" => "Retrying claim in 60s".to_owned(),
      "Captcha: waiting 5 minutes" => "Captcha pause (5 min)".to_owned(),
      "Accepting…" => String::new(),
      other if other.starts_with("Claim failed, retrying in ") => "Claim retry paused".to_owned(),
      other => other.to_owned(),
   }
}

fn button(tag: u32, label: &str, primary: bool) -> PanelButton {
   PanelButton {
      tag,
      label: label.to_owned(),
      icon: None,
      active: primary,
   }
}

fn push_auto_claim(buttons: &mut Vec<PanelButton>, auto_claim: bool) {
   if auto_claim {
      buttons.push(button(AUTO_CLAIM_TAG, "Stop auto claim", true));
   } else {
      buttons.push(button(AUTO_CLAIM_TAG, "Auto claim", false));
   }
}

fn summary(queued: usize, failed: usize, claimable: usize) -> String {
   let mut parts = Vec::new();
   if queued > 0 {
      parts.push(format!("{queued} queued"));
   }
   if failed > 0 {
      parts.push(format!("{failed} failed"));
   }
   if claimable > 0 {
      parts.push(format!("{claimable} claimable"));
   }
   parts.join(" · ")
}

fn build_panel(
   engine: &Engine,
   quests: &[Quest],
   paused_focus: Option<&str>,
   now_ms: u64,
) -> Option<Panel> {
   let focus = focus_id(engine, paused_focus).and_then(|id| engine.item(id));
   let claimable = quests
      .iter()
      .filter(|quest| quest.completed && !quest.claimed && !quest.expired(now_ms))
      .count();

   let failed = engine
      .items
      .iter()
      .filter(|entry| entry.phase == Phase::Failed)
      .count();

   if let Some(item) = focus {
      let quest = quests.iter().find(|quest| quest.id == item.quest_id);
      let name = quest.map_or(item.quest_id.as_str(), |quest| quest.name.as_str());
      let (percent, fraction) = quest.map_or((item.percent.min(100), item.percent as f32 / 100.0), |quest| {
         let active = engine.running && item.phase == Phase::Running;
         let optimistic = quest
            .task
            .is_watch()
            .then(|| f64::from(item.timestamp_sent));
         (
            quest.percent_at(now_ms, active, optimistic),
            quest.fraction_at(now_ms, active, optimistic),
         )
      });
      let queued = engine
         .items
         .iter()
         .filter(|entry| entry.quest_id != item.quest_id && pending(engine, entry))
         .count();
      let phase = active_phase(engine, item);
      let detail = clean_detail(&item.detail, name);
      let mut status = if detail.is_empty() {
         phase
      } else {
         format!("{phase} · {detail}")
      };
      if !engine.running {
         status = if detail.is_empty() {
            "Paused".to_owned()
         } else {
            format!("Paused · {detail}")
         };
      }
      status = clip(&status, 36);
      let counts = summary(queued, failed, claimable);
      let subtitle = if counts.is_empty() {
         status
      } else {
         format!("{status}\n{counts}")
      };
      let mut buttons = Vec::new();
      if engine.running {
         buttons.push(button(TOGGLE_TAG, "Pause", true));
      } else {
         buttons.push(button(TOGGLE_TAG, "Start", true));
      }
      if failed > 0 {
         buttons.push(button(RETRY_TAG, "Retry failed", false));
      }
      buttons.push(button(CANCEL_TAG, "Cancel", false));
      push_auto_claim(&mut buttons, engine.auto_claim);
      let progress = Some(PanelProgress {
         value: fraction.clamp(0.0, 1.0),
         start: format!("{percent}%"),
         end: "100%".to_owned(),
      });
      return Some(Panel {
         image: None,
         title: clip(name, 32),
         subtitle,
         progress,
         buttons,
      });
   }

   let queued = engine.items.iter().filter(|entry| pending(engine, entry)).count();

   let counts = summary(queued, failed, claimable);
   let subtitle = if counts.is_empty() {
      if quests.is_empty() {
         "Loading quests…".to_owned()
      } else {
         "All quests done".to_owned()
      }
   } else if queued == 0 && failed == 0 && claimable > 0 {
      if !engine.auto_claim {
         format!("{counts} · auto claim off")
      } else if !engine.running {
         format!("{counts} · press Start")
      } else {
         counts
      }
   } else {
      counts
   };
   let mut buttons = Vec::new();
   if engine.running {
      buttons.push(button(TOGGLE_TAG, "Pause", true));
   } else {
      buttons.push(button(TOGGLE_TAG, "Start", true));
   }
   if failed > 0 {
      buttons.push(button(RETRY_TAG, "Retry failed", false));
   }
   push_auto_claim(&mut buttons, engine.auto_claim);
   Some(Panel {
      image: None,
      title: "Questcord-RS".to_owned(),
      subtitle,
      progress: None,
      buttons,
   })
}
