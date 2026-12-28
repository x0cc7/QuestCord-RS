
use crate::json::Json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskKind {
   Watch,
   Play,
   Stream,
   Activity,
   Unknown,
}

impl TaskKind {
   #[must_use]
   pub const fn label(self) -> &'static str {
      match self {
         Self::Watch => "Video",
         Self::Play => "Play",
         Self::Stream => "Stream",
         Self::Activity => "Activity",
         Self::Unknown => "Quest",
      }
   }

   #[must_use]
   pub fn from_key(key: &str) -> Self {
      if key.starts_with("WATCH") {
         Self::Watch
      } else if key.starts_with("STREAM") {
         Self::Stream
      } else if key.starts_with("PLAY_ACTIVITY") || key.starts_with("ACTIVITY") {
         Self::Activity
      } else if matches!(key, "PLAY_ON_DESKTOP" | "PLAY_ON_DESKTOP_V2") {
         Self::Play
      } else {
         Self::Unknown
      }
   }

   #[must_use]
   pub const fn spoofable(self) -> bool {
      matches!(self, Self::Watch | Self::Play | Self::Activity)
   }

   #[must_use]
   pub const fn is_watch(self) -> bool {
      matches!(self, Self::Watch)
   }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quest {
   pub id: String,
   pub name: String,
   pub game: String,
   pub reward: String,
   pub orb_amount: u32,
   pub claim_platform: u32,
   pub claim_location: u32,
   pub task: TaskKind,
   pub task_key: String,
   pub application_id: String,
   pub required_seconds: u32,
   pub progress: f64,
   pub heartbeat_at_ms: Option<u64>,
   pub enrolled: bool,
   pub enrolled_at_ms: Option<u64>,
   pub completed: bool,
   pub claimed: bool,
   pub traffic_metadata_raw: Option<String>,
   pub traffic_metadata_sealed: Option<String>,
   pub expires_at: Option<String>,
   pub expires_at_ms: Option<u64>,
}

const PREFERRED_TASKS: &[&str] = &[
   "WATCH_VIDEO",
   "WATCH_VIDEO_ON_DESKTOP",
   "WATCH_VIDEO_ON_MOBILE",
   "PLAY_ON_DESKTOP",
   "STREAM_ON_DESKTOP",
   "PLAY_ACTIVITY",
];

impl Quest {
   #[must_use]
   pub fn parse(value: &Json) -> Option<Self> {
      let id = value.get("id")?.as_str()?.to_owned();
      let config = value.get("config");
      let messages = config.and_then(|c| c.get("messages"));
      let application = config.and_then(|c| c.get("application"));

      let name = messages
         .and_then(|m| m.get("quest_name"))
         .and_then(Json::as_str)
         .filter(|s| !s.is_empty())
         .or_else(|| {
            messages
               .and_then(|m| m.get("game_title"))
               .and_then(Json::as_str)
         })
         .or_else(|| application.and_then(|a| a.get("name")).and_then(Json::as_str))
         .unwrap_or("Untitled quest")
         .to_owned();
      let game = application
         .and_then(|a| a.get("name"))
         .and_then(Json::as_str)
         .unwrap_or("")
         .to_owned();

      let (reward, orb_amount) = config.map_or_else(|| ("Reward".to_owned(), 0), parse_reward);
      let (claim_platform, claim_location) = (0, 11);

      let (task_key, task, required_seconds) =
         config.map_or_else(|| ("".to_owned(), TaskKind::Unknown, 0), parse_task);
      let application_id = config.map_or_else(String::new, |c| parse_application_id(c, &task_key));
      let traffic_metadata_raw = value
         .get("traffic_metadata_raw")
         .filter(|v| !v.is_null())
         .or_else(|| config.and_then(|c| c.get("traffic_metadata_raw")).filter(|v| !v.is_null()))
         .map(Json::to_text);
      let traffic_metadata_sealed = value
         .get("traffic_metadata_sealed")
         .filter(|v| !v.is_null())
         .or_else(|| config.and_then(|c| c.get("traffic_metadata_sealed")).filter(|v| !v.is_null()))
         .map(Json::to_text);

      let status = value.get("user_status");
      let enrolled_at = status.and_then(|s| s.get("enrolled_at"));
      let completed_at = status.and_then(|s| s.get("completed_at"));
      let claimed_at = status.and_then(|s| s.get("claimed_at"));
      let enrolled_at_ms = enrolled_at
         .and_then(Json::as_str)
         .and_then(parse_iso_ms);
      let progress = status.map_or(0.0, |s| progress_of(s, &task_key));
      let heartbeat_at_ms = status.and_then(|s| heartbeat_of(s, &task_key));
      let expires_at = config
         .and_then(|c| c.get("expires_at"))
         .and_then(Json::as_str)
         .filter(|s| !s.is_empty())
         .map(str::to_owned);
      let expires_at_ms = expires_at.as_deref().and_then(parse_iso_ms);
      let completed = present(completed_at) || status.is_some_and(|s| completed_of(s, &task_key));

      Some(Self {
         id,
         name,
         game,
         reward,
         orb_amount,
         claim_platform,
         claim_location,
         task,
         task_key,
         application_id,
         required_seconds,
         progress,
         heartbeat_at_ms,
         enrolled: status.is_some_and(enrolled_of),
         enrolled_at_ms,
         completed,
         claimed: present(claimed_at),
         traffic_metadata_raw,
         traffic_metadata_sealed,
         expires_at,
         expires_at_ms,
      })
   }

   #[must_use]
   pub fn list(response: &Json) -> Vec<Self> {
      response
         .get("quests")
         .map(Json::items)
         .unwrap_or_default()
         .iter()
         .filter_map(Self::parse)
         .collect()
   }

   pub fn apply_status(&mut self, response: &Json) -> bool {
      let status = [
         "user_status",
         "userStatus",
         "quest_user_status",
         "questUserStatus",
      ]
      .iter()
      .find_map(|key| response.get(key))
      .filter(|status| matches!(status, Json::Obj(_)))
      .unwrap_or(response);
      if !matches!(status, Json::Obj(_)) {
         return false;
      }
      if status.get("progress").is_some() {
         self.progress = progress_of(status, &self.task_key);
         self.heartbeat_at_ms = heartbeat_of(status, &self.task_key);
      }
      if enrolled_of(status) {
         self.enrolled = true;
         if self.enrolled_at_ms.is_none() {
            self.enrolled_at_ms = status
               .get("enrolled_at")
               .and_then(Json::as_str)
               .and_then(parse_iso_ms);
         }
      }
      if completed_of(status, &self.task_key) {
         self.completed = true;
      }
      if present(status.get("claimed_at")) || present(status.get("claimedAt")) {
         self.claimed = true;
      }
      true
   }

   #[must_use]
   pub fn fraction(&self) -> f32 {
      self.fraction_at(0, false, None)
   }

   #[must_use]
   pub fn fraction_at(&self, now_ms: u64, active: bool, optimistic_seconds: Option<f64>) -> f32 {
      #[expect(clippy::cast_possible_truncation, reason = "progress is a small ratio")]
      let value = self.percent_complete_at(now_ms, active, optimistic_seconds) as f32;
      value
   }

   #[must_use]
   pub fn percent(&self) -> u32 {
      self.percent_at(0, false, None)
   }

   #[must_use]
   pub fn percent_at(&self, now_ms: u64, active: bool, optimistic_seconds: Option<f64>) -> u32 {
      if self.completed || self.claimed {
         return 100;
      }
      let ratio = self.percent_complete_at(now_ms, active, optimistic_seconds);
      #[expect(
         clippy::cast_possible_truncation,
         clippy::cast_sign_loss,
         reason = "a percentage from 0 to 100"
      )]
      let pct = (ratio * 100.0).floor().clamp(0.0, 100.0) as u32;
      pct
   }

   #[must_use]
   pub fn percent_complete_at(
      &self,
      now_ms: u64,
      active: bool,
      optimistic_seconds: Option<f64>,
   ) -> f64 {
      if self.completed || self.claimed {
         return 1.0;
      }
      if self.required_seconds == 0 {
         return 0.0;
      }
      let target = f64::from(self.required_seconds);
      let mut value = self.progress.max(optimistic_seconds.unwrap_or(0.0));
      if active
         && matches!(self.task, TaskKind::Play | TaskKind::Activity)
         && let Some(beat) = self.heartbeat_at_ms
      {
         let elapsed = now_ms.saturating_sub(beat) as f64 / 1000.0;
         value += floor_to(elapsed, 2);
      }
      let capped = floor_to(value.min(target * 0.99), 2).max(0.0);
      floor_to((capped / target).min(1.0), 4)
   }

   #[must_use]
   pub fn reward_is_orbs(&self) -> bool {
      self.orb_amount > 0 || self.reward.to_ascii_lowercase().contains("orb")
   }

   #[must_use]
   pub fn spoofable(&self) -> bool {
      self.task.spoofable() && self.required_seconds > 0 && !self.completed && !self.claimed
   }

   #[must_use]
   pub fn addable(&self) -> bool {
      if self.claimed || self.completed {
         return false;
      }
      if self.task.spoofable() && self.required_seconds > 0 {
         return true;
      }
      false
   }

   #[must_use]
   pub fn ineligible_reason(&self) -> Option<String> {
      if self.claimed {
         return Some("Reward already claimed".to_owned());
      }
      if self.completed {
         return Some("Completed".to_owned());
      }
      if !self.task.spoofable() {
         return Some(format!("{} quests cannot be automated yet", self.task.label()));
      }
      if self.required_seconds == 0 {
         return Some("Quest length is unknown".to_owned());
      }
      None
   }

   #[must_use]
   pub fn seconds_left(&self, now_ms: u64) -> Option<u64> {
      let expires = self.expires_at_ms?;
      Some(expires.saturating_sub(now_ms) / 1000)
   }

   #[must_use]
   pub fn expired(&self, now_ms: u64) -> bool {
      self.expires_at_ms.is_some_and(|at| at <= now_ms)
   }

   #[must_use]
   pub fn listed(&self, now_ms: u64) -> bool {
      !self.claimed
         && !self.completed
         && self.task.spoofable()
         && self.required_seconds > 0
         && !self.expired(now_ms)
   }

   #[must_use]
   pub fn time_left_label(&self, now_ms: u64) -> Option<String> {
      let seconds = self.seconds_left(now_ms)?;
      if seconds == 0 {
         return None;
      }
      let days = seconds / 86_400;
      let hours = seconds % 86_400 / 3_600;
      let minutes = seconds % 3_600 / 60;
      Some(if days > 0 {
         format!("Expires in {days}d {hours}h")
      } else if hours > 0 {
         format!("Expires in {hours}h {minutes}m")
      } else {
         format!("Expires in {}m", minutes.max(1))
      })
   }
}

fn present(value: Option<&Json>) -> bool {
   matches!(value, Some(v) if !v.is_null())
}

fn floor_to(value: f64, decimals: u32) -> f64 {
   #[expect(clippy::cast_possible_wrap, reason = "decimal counts are tiny")]
   let factor = 10_f64.powi(decimals as i32);
   (value * factor).floor() / factor
}

fn heartbeat_of(status: &Json, task_key: &str) -> Option<u64> {
   let heartbeat = status.get("progress")?.get(task_key)?.get("heartbeat")?;
   let raw = heartbeat
      .get("last_beat_at")
      .or_else(|| heartbeat.get("lastBeatAt"))?;
   if let Some(text) = raw.as_str()
      && let Some(ms) = parse_iso_ms(text)
   {
      return Some(ms);
   }
   let number = raw.as_f64()?.max(0.0);
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "epoch milliseconds are non-negative"
   )]
   let ms = number as u64;
   Some(ms)
}

fn enrolled_of(status: &Json) -> bool {
   present(status.get("enrolled_at"))
      || present(status.get("enrolledAt"))
      || status.get("enrolled").and_then(Json::as_bool).unwrap_or(false)
}

#[must_use]
pub fn completed_of(status: &Json, task_key: &str) -> bool {
   if present(status.get("completed_at")) || present(status.get("completedAt")) {
      return true;
   }
   status
      .get("progress")
      .and_then(|progress| progress.get(task_key))
      .is_some_and(|entry| present(entry.get("completed_at")) || present(entry.get("completedAt")))
}

#[must_use]
pub fn progress_of(status: &Json, task_key: &str) -> f64 {
   let Some(progress) = status.get("progress") else {
      return 0.0;
   };
   let mut value = progress.get(task_key).and_then(|entry| {
      entry
         .get("value")
         .and_then(Json::as_f64)
         .or_else(|| entry.as_f64())
   });
   if value.is_none() {
      value = progress
         .get("value")
         .and_then(Json::as_f64)
         .or_else(|| progress.as_f64());
   }
   if value.is_none() && matches!(progress, Json::Obj(_)) {
      value = progress
         .entries()
         .iter()
         .filter_map(|(_, entry)| entry.get("value").and_then(Json::as_f64))
         .reduce(f64::max);
   }
   value.unwrap_or(0.0).max(0.0)
}

fn parse_application_id(config: &Json, task_key: &str) -> String {
   let tasks = config
      .get("task_config_v2")
      .and_then(|t| t.get("tasks"))
      .or_else(|| config.get("task_config").and_then(|t| t.get("tasks")));
   let from_task = tasks
      .and_then(|tasks| tasks.get(task_key))
      .and_then(|task| task.get("applications"))
      .and_then(|applications| applications.items().first())
      .and_then(|application| application.get("id"))
      .and_then(Json::as_str);
   from_task
      .or_else(|| {
         config
            .get("application")
            .and_then(|application| application.get("id"))
            .and_then(Json::as_str)
      })
      .unwrap_or("")
      .to_owned()
}

fn items_at<'a>(value: &'a Json, path: &[&str]) -> Option<&'a [Json]> {
   let found = value.at(path)?;
   if found.items().is_empty() {
      None
   } else {
      Some(found.items())
   }
}

fn parse_reward(config: &Json) -> (String, u32) {
   let rewards = items_at(config, &["rewards_config", "rewards"])
      .or_else(|| items_at(config, &["rewards", "rewards"]))
      .or_else(|| items_at(config, &["rewards"]));

   let Some(rewards) = rewards else {
      return ("Reward".to_owned(), 0);
   };

   let mut label: Option<String> = None;
   let mut orbs = 0u32;
   for reward in rewards {
      let name = reward
         .at(&["messages", "name"])
         .and_then(Json::as_str)
         .filter(|s| !s.is_empty());
      if label.is_none() {
         label = name.map(str::to_owned);
      }
      let quantity = reward
         .get("orb_quantity")
         .and_then(Json::as_f64)
         .or_else(|| reward.at(&["orb_quantity"]).and_then(Json::as_f64))
         .unwrap_or(0.0);
      #[expect(
         clippy::cast_possible_truncation,
         clippy::cast_sign_loss,
         reason = "orb quantities are small whole numbers"
      )]
      let quantity = quantity.max(0.0).round() as u32;
      if quantity > 0 {
         orbs = orbs.saturating_add(quantity);
      } else if let Some(name) = name
         && name.to_ascii_lowercase().contains("orb")
      {
         orbs = orbs.saturating_add(leading_number(name));
      }
   }

   let label = label.unwrap_or_else(|| {
      if orbs > 0 {
         format!("{orbs} Orbs")
      } else {
         "Reward".to_owned()
      }
   });
   (label, orbs)
}

fn leading_number(text: &str) -> u32 {
   let digits: String = text
      .chars()
      .skip_while(|c| !c.is_ascii_digit())
      .take_while(char::is_ascii_digit)
      .collect();
   digits.parse::<u32>().unwrap_or(0)
}

fn parse_task(config: &Json) -> (String, TaskKind, u32) {
   let v2 = config.get("task_config_v2");
   let legacy = config.get("task_config");
   let tasks = v2
      .and_then(|t| t.get("tasks"))
      .or_else(|| legacy.and_then(|t| t.get("tasks")));

   let named = v2
      .and_then(|t| t.get("task_key").or_else(|| t.get("task")))
      .and_then(Json::as_str)
      .or_else(|| {
         legacy
            .and_then(|t| t.get("task_key").or_else(|| t.get("task")))
            .and_then(Json::as_str)
      });

   let Some(tasks) = tasks.and_then(|t| match t {
      Json::Obj(entries) => Some(entries.as_slice()),
      _ => None,
   }) else {
      return (
         named.unwrap_or("").to_owned(),
         named.map_or(TaskKind::Unknown, TaskKind::from_key),
         0,
      );
   };

   let key = named
      .filter(|key| tasks.iter().any(|(name, _)| name == key))
      .map(str::to_owned)
      .or_else(|| {
         PREFERRED_TASKS
            .iter()
            .find(|wanted| tasks.iter().any(|(name, _)| name == *wanted))
            .map(|key| (*key).to_owned())
      })
      .or_else(|| {
         tasks
            .iter()
            .find(|(_, value)| matches!(value, Json::Obj(_)))
            .map(|(name, _)| name.clone())
      })
      .unwrap_or_default();

   let seconds = tasks
      .iter()
      .find(|(name, _)| *name == key)
      .map(|(_, value)| task_seconds(value))
      .unwrap_or(0);

   (key.clone(), TaskKind::from_key(&key), seconds)
}

fn task_seconds(value: &Json) -> u32 {
   let raw = value
      .get("seconds")
      .and_then(Json::as_f64)
      .or_else(|| value.get("target").and_then(Json::as_f64))
      .or_else(|| value.get("duration").and_then(Json::as_f64))
      .or_else(|| value.as_f64())
      .unwrap_or(0.0);
   if !raw.is_finite() || raw <= 0.0 {
      return 0;
   }
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "a task length in seconds"
   )]
   let seconds = raw.ceil().min(f64::from(u32::MAX)) as u32;
   seconds
}

fn parse_iso_ms(text: &str) -> Option<u64> {
   let bytes = text.as_bytes();
   if bytes.len() < 20 {
      return None;
   }
   let field = |start: usize, len: usize| -> Option<i64> {
      std::str::from_utf8(bytes.get(start..start + len)?)
         .ok()?
         .parse::<i64>()
         .ok()
   };
   let year = field(0, 4)?;
   let month = field(5, 2)?;
   let day = field(8, 2)?;
   let hour = field(11, 2)?;
   let minute = field(14, 2)?;
   let second = field(17, 2)?;
   if !(1..=12).contains(&month)
      || !(1..=31).contains(&day)
      || hour > 23
      || minute > 59
      || second > 60
   {
      return None;
   }
   let millis = bytes
      .get(20..)
      .filter(|rest| rest.first() == Some(&b'.'))
      .map(|rest| {
         let digits: String = rest
            .iter()
            .skip(1)
            .take_while(|b| b.is_ascii_digit())
            .take(3)
            .map(|&b| b as char)
            .collect();
         let padded = format!("{digits:0<3}");
         padded.parse::<u64>().unwrap_or(0)
      })
      .unwrap_or(0);

   let days = days_from_civil(year, month, day);
   if days < 0 {
      return None;
   }
   let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
   u64::try_from(seconds)
      .ok()
      .map(|seconds| seconds * 1000 + millis)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
   let year = year - i64::from(month <= 2);
   let era = if year >= 0 { year } else { year - 399 } / 400;
   let yoe = year - era * 400;
   let mp = month + if month > 2 { -3 } else { 9 };
   let doy = (153 * mp + 2) / 5 + day - 1;
   let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
   era * 146_097 + doe - 719_468
}
