
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
   Bool(bool),
   Text(String),
   Number(f64),
   None,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlKind {
   Toggle,
   Select(&'static [(&'static str, &'static str)]),
   Slider {
      min:    f64,
      max:    f64,
      step:   f64,
      suffix: Option<&'static str>,
   },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingDef {
   pub key:         &'static str,
   pub title:       &'static str,
   pub description: &'static str,
   pub control:     ControlKind,
}

const HEARTBEATS: &[(&str, &str)] = &[("fast", "Fast"), ("normal", "Normal"), ("slow", "Slow")];
const QUEUE_PREFERENCES: &[(&str, &str)] = &[
   ("videos", "Videos first"),
   ("games", "Games first"),
   ("mixed", "Mixed"),
];

pub static SETTING_DEFS: &[SettingDef] = &[
   SettingDef {
      key:         "showNotifications",
      title:       "Show notifications",
      description: "Show toasts and banners for quest events",
      control:     ControlKind::Toggle,
   },
   SettingDef {
      key:         "queuePreference",
      title:       "Queue preference",
      description: "Which kind of quest the queue works on first",
      control:     ControlKind::Select(QUEUE_PREFERENCES),
   },
   SettingDef {
      key:         "autoEnrollQuests",
      title:       "Auto enroll quests",
      description: "Add eligible quests to the queue automatically",
      control:     ControlKind::Toggle,
   },
   SettingDef {
      key:         "activityHeartbeat",
      title:       "Activity heartbeat",
      description: "How often play and activity quests report progress",
      control:     ControlKind::Select(HEARTBEATS),
   },
   SettingDef {
      key:         "videoConcurrency",
      title:       "Video concurrency",
      description: "Video quests allowed to run at once",
      control:     ControlKind::Slider {
         min:    1.0,
         max:    5.0,
         step:   1.0,
         suffix: None,
      },
   },
   SettingDef {
      key:         "gameConcurrency",
      title:       "Game concurrency",
      description: "Game and activity quests allowed to run at once",
      control:     ControlKind::Slider {
         min:    1.0,
         max:    5.0,
         step:   1.0,
         suffix: None,
      },
   },
   SettingDef {
      key:         "debugMode",
      title:       "Debug logging",
      description: "Log extra detail to the console",
      control:     ControlKind::Toggle,
   },
];

pub static SETTINGS_DESCRIPTORS: &[SettingDef] = SETTING_DEFS;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
   pub show_notifications: bool,
   pub queue_preference: String,
   pub auto_enroll_quests: bool,
   pub activity_heartbeat: String,
   pub video_concurrency: f64,
   pub game_concurrency: f64,
   pub debug_mode: bool,
}

impl Default for Config {
   fn default() -> Self {
      Self {
         show_notifications: true,
         queue_preference:   "videos".to_owned(),
         auto_enroll_quests: true,
         activity_heartbeat: "fast".to_owned(),
         video_concurrency:  2.0,
         game_concurrency:   1.0,
         debug_mode:         false,
      }
   }
}

impl Config {
   #[must_use]
   pub fn get(&self, key: &str) -> SettingValue {
      match key {
         "showNotifications" => SettingValue::Bool(self.show_notifications),
         "queuePreference" => SettingValue::Text(self.queue_preference.clone()),
         "autoEnrollQuests" => SettingValue::Bool(self.auto_enroll_quests),
         "activityHeartbeat" => SettingValue::Text(self.activity_heartbeat.clone()),
         "videoConcurrency" => SettingValue::Number(self.video_concurrency),
         "gameConcurrency" => SettingValue::Number(self.game_concurrency),
         "debugMode" => SettingValue::Bool(self.debug_mode),
         _ => SettingValue::None,
      }
   }

   pub fn set(&mut self, key: &str, value: SettingValue) -> bool {
      match (key, value) {
         ("showNotifications", SettingValue::Bool(flag)) => self.show_notifications = flag,
         ("queuePreference", SettingValue::Text(text)) => {
            if !matches!(text.as_str(), "videos" | "games" | "mixed") {
               return false;
            }
            self.queue_preference = text;
         },
         ("autoEnrollQuests", SettingValue::Bool(flag)) => self.auto_enroll_quests = flag,
         ("activityHeartbeat", SettingValue::Text(text)) => {
            if !matches!(text.as_str(), "fast" | "normal" | "slow") {
               return false;
            }
            self.activity_heartbeat = text;
         },
         ("videoConcurrency", SettingValue::Number(value)) => {
            self.video_concurrency = Self::finite_or(value, 2.0);
         },
         ("gameConcurrency", SettingValue::Number(value)) => {
            self.game_concurrency = Self::finite_or(value, 1.0);
         },
         ("debugMode", SettingValue::Bool(flag)) => self.debug_mode = flag,
         _ => return false,
      }
      true
   }

   fn finite_or(value: f64, fallback: f64) -> f64 {
      if value.is_finite() { value } else { fallback }
   }

   #[must_use]
   pub fn heartbeat_ms(&self) -> u32 {
      match self.activity_heartbeat.as_str() {
         "slow" => 5_000,
         "normal" => 2_000,
         _ => 900,
      }
   }

   #[must_use]
   pub fn video_slots(&self) -> usize {
      Self::slots(self.video_concurrency).min(2)
   }

   #[must_use]
   pub fn game_slots(&self) -> usize {
      1
   }

   fn slots(value: f64) -> usize {
      if !value.is_finite() || value < 1.0 {
         return 1;
      }
      #[expect(
         clippy::cast_possible_truncation,
         clippy::cast_sign_loss,
         reason = "concurrency is a small whole number"
      )]
      let count = value.round().clamp(1.0, 5.0) as usize;
      count
   }
}
