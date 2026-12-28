
pub mod config;
pub mod engine;
pub mod json;
pub mod model;

pub use config::{
   Config,
   ControlKind,
   SETTING_DEFS,
   SETTINGS_DESCRIPTORS,
   SettingDef,
   SettingValue,
};
pub use engine::{
   CardAction,
   Engine,
   Event,
   HttpOutcome,
   MAX_ATTEMPTS,
   Op,
   Phase,
   QueueItem,
};
pub use json::Json;
pub use model::{
   Quest,
   TaskKind,
};

pub const QUESTS_PATH: &str = "/quests/@me";

pub const QUEUE_STORAGE_KEY: &str = "queue";

pub const REFRESH_INTERVAL_MS: u64 = 5_000;

#[must_use]
pub fn parse_quests(body: &str) -> Option<Vec<Quest>> {
   let json = Json::parse(body)?;
   json.get("quests")?;
   Some(Quest::list(&json))
}

#[must_use]
pub fn retry_after_ms(body: &str, header: Option<&str>) -> Option<u64> {
   if let Some(json) = Json::parse(body)
      && let Some(seconds) = json.get("retry_after").and_then(Json::as_f64)
      && seconds.is_finite()
      && seconds >= 0.0
   {
      #[expect(
         clippy::cast_possible_truncation,
         clippy::cast_sign_loss,
         reason = "a small retry delay in seconds"
      )]
      let ms = (seconds * 1000.0).ceil().min(u64::MAX as f64) as u64;
      return Some(ms.max(100));
   }
   let header = header?;
   let seconds = header.trim().parse::<f64>().ok()?;
   if !seconds.is_finite() || seconds < 0.0 {
      return None;
   }
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "a small retry delay in seconds"
   )]
   let ms = (seconds * 1000.0).ceil().min(u64::MAX as f64) as u64;
   Some(ms.max(100))
}

#[cfg(test)]
mod tests {
   use super::*;

   const SAMPLE: &str = r#"{
      "quests": [
         {
            "id": "1001",
            "config": {
               "expires_at": "2027-01-15T12:00:00.000Z",
               "application": { "id": "42", "name": "Hero Wars: Alliance Mobile" },
               "messages": { "quest_name": "Hero Wars: Alliance Mobile" },
               "rewards_config": {
                  "rewards": [
                     { "type": 4, "orb_quantity": 200, "messages": { "name": "200 Orbs" } }
                  ]
               },
               "task_config_v2": {
                  "tasks": {
                     "WATCH_VIDEO": { "seconds": 900 },
                     "WATCH_VIDEO_ON_MOBILE": { "seconds": 900 },
                     "WATCH_VIDEO_ON_DESKTOP": { "seconds": 900 }
                  }
               }
            },
            "user_status": {
               "enrolled_at": null,
               "progress": { "value": 0 },
               "completed_at": null,
               "claimed_at": null
            }
         },
         {
            "id": "1002",
            "config": {
               "application": { "name": "Lost Order" },
               "messages": { "quest_name": "Lost Order" },
               "rewards": { "rewards": [ { "messages": { "name": "200 Orbs" } } ] },
               "task_config": { "tasks": { "PLAY_ON_DESKTOP": { "seconds": 3600 } } }
            },
            "user_status": { "enrolled_at": "2026-12-01T00:00:00Z", "progress": { "value": 600 } }
         }
      ]
   }"#;

   fn sample_quests() -> Vec<Quest> {
      parse_quests(SAMPLE).expect("sample parses")
   }

   #[test]
   fn json_round_trips_and_escapes() {
      let text = r#"{"a":[1,2.5,true,null,"x\n\"y\"\u00e9"],"b":{"c":"d"}}"#;
      let parsed = Json::parse(text).expect("valid json");
      assert_eq!(parsed.get("b").and_then(|b| b.get("c")).and_then(Json::as_str), Some("d"));
      let text2 = parsed.to_text();
      assert_eq!(Json::parse(&text2), Some(parsed));
      assert!(Json::parse("{").is_none());
      assert!(Json::parse("{} trailing").is_none());
   }

   #[test]
   fn quest_parsing_reads_name_reward_task_and_status() {
      let quests = sample_quests();
      assert_eq!(quests.len(), 2);

      let video = &quests[0];
      assert_eq!(video.id, "1001");
      assert_eq!(video.name, "Hero Wars: Alliance Mobile");
      assert_eq!(video.game, "Hero Wars: Alliance Mobile");
      assert_eq!(video.reward, "200 Orbs");
      assert_eq!(video.orb_amount, 200);
      assert_eq!(video.task, TaskKind::Watch);
      assert_eq!(video.task_key, "WATCH_VIDEO");
      assert_eq!(video.required_seconds, 900);
      assert!(!video.enrolled && !video.completed && !video.claimed);
      assert!(video.reward_is_orbs());
      assert!(video.spoofable());
      assert!(video.addable());
      assert_eq!(video.percent(), 0);
      assert_eq!(video.expires_at_ms, Some(1_800_014_400_000));
      assert_eq!(video.time_left_label(1_800_014_400_000 - 90_061_000), Some("Expires in 1d 1h".to_owned()));

      let game = &quests[1];
      assert_eq!(game.name, "Lost Order");
      assert_eq!(game.task, TaskKind::Play);
      assert_eq!(game.required_seconds, 3600);
      assert!(game.enrolled);
      assert!(game.spoofable());
      assert!(game.addable());
      assert_eq!(game.percent(), 16);
      assert!(game.ineligible_reason().is_none());
   }

   #[test]
   fn quest_listing_hides_unsupported_expired_and_finished() {
      let quests = sample_quests();
      let now = 1_700_000_000_000u64;
      assert!(quests[0].listed(now));
      assert!(quests[1].listed(now));

      let mut expired = quests[0].clone();
      expired.expires_at_ms = Some(now - 1);
      assert!(expired.expired(now));
      assert!(!expired.listed(now));

      let mut finished = quests[0].clone();
      finished.completed = true;
      assert!(!finished.listed(now));

      let mut claimed = quests[0].clone();
      claimed.claimed = true;
      assert!(!claimed.listed(now));

      let mut unsupported = quests[0].clone();
      unsupported.task = TaskKind::Stream;
      assert!(!unsupported.listed(now));

      let mut unknown_length = quests[0].clone();
      unknown_length.required_seconds = 0;
      assert!(!unknown_length.listed(now));
   }

   #[test]
   fn progress_matches_discord_floor_cap_and_heartbeat_clock() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].task = TaskKind::Play;
      quests[0].task_key = "PLAY_ON_DESKTOP".to_owned();
      quests[0].required_seconds = 100;
      quests[0].progress = 20.0;
      quests[0].heartbeat_at_ms = Some(1_000_000);
      let quest = &quests[0];

      assert_eq!(quest.percent_at(1_000_000, false, None), 20);
      assert_eq!(quest.percent_at(1_015_500, true, None), 35);
      assert_eq!(quest.fraction_at(1_015_500, true, None), 0.355);
      assert_eq!(quest.percent_at(1_015_500, false, None), 20);
      assert_eq!(quest.percent_at(1_015_500, true, Some(25.0)), 40);

      let status = Json::parse(
         r#"{"progress":{"PLAY_ON_DESKTOP":{"value":99.9,"heartbeat":{"last_beat_at":"2026-12-01T00:00:00Z"}}}}"#,
      )
      .unwrap();
      assert!(quests[0].apply_status(&status));
      assert_eq!(quests[0].heartbeat_at_ms, Some(1_796_083_200_000));
      assert_eq!(quests[0].percent_at(1_796_083_200_000, true, None), 99);
      assert_eq!(quests[0].fraction_at(1_796_083_200_000, true, None), 0.99);
      quests[0].completed = true;
      assert_eq!(quests[0].percent_at(1_796_083_200_000, true, None), 100);
   }

   #[test]
   fn retry_after_reads_body_and_header() {
      assert_eq!(retry_after_ms(r#"{"retry_after":1.5}"#, None), Some(1500));
      assert_eq!(retry_after_ms("", Some("2")), Some(2000));
      assert_eq!(retry_after_ms("not json", None), None);
   }

   #[test]
   fn config_defaults_match_original_settings() {
      let mut cfg = Config::default();
      assert_eq!(cfg.get("showNotifications"), SettingValue::Bool(true));
      assert_eq!(cfg.get("queuePreference"), SettingValue::Text("videos".to_owned()));
      assert_eq!(cfg.get("autoEnrollQuests"), SettingValue::Bool(true));
      assert_eq!(cfg.get("activityHeartbeat"), SettingValue::Text("fast".to_owned()));
      assert_eq!(cfg.get("videoConcurrency"), SettingValue::Number(2.0));
      assert_eq!(cfg.get("gameConcurrency"), SettingValue::Number(1.0));
      assert_eq!(cfg.get("debugMode"), SettingValue::Bool(false));
      assert_eq!(cfg.heartbeat_ms(), 900);
      assert_eq!(SettingValue::None, cfg.get("nope"));
      assert!(!cfg.set("nope", SettingValue::Bool(true)));

      assert!(cfg.set("debugMode", SettingValue::Bool(true)));
      assert!(cfg.set("videoConcurrency", SettingValue::Number(5.0)));
      assert!(cfg.set("gameConcurrency", SettingValue::Number(5.0)));
      assert_eq!(cfg.video_slots(), 2);
      assert_eq!(cfg.game_slots(), 1);
      assert!(!cfg.set("debugMode", SettingValue::Text("x".to_owned())));
      assert!(!cfg.set("queuePreference", SettingValue::Text("nope".to_owned())));
   }

   #[test]
   fn setting_defs_cover_every_config_key() {
      let cfg = Config::default();
      for def in SETTING_DEFS {
         assert_ne!(cfg.get(def.key), SettingValue::None, "missing config key {}", def.key);
      }
   }

   #[test]
   fn queue_adds_removes_and_persists() {
      let mut engine = Engine::default();
      assert!(engine.add("1001"));
      assert!(!engine.add("1001"));
      assert!(engine.contains("1001"));
      assert_eq!(engine.pending_count(), 1);
      assert_eq!(engine.active(), None);
      let saved = engine.to_json();
      let restored = Engine::from_json(&saved).expect("restores");
      assert_eq!(restored.items.len(), 1);
      assert_eq!(restored.items[0].quest_id, "1001");
      assert_eq!(restored.items[0].phase, Phase::Paused);
      assert!(engine.remove("1001"));
      assert!(!engine.remove("1001"));
   }

   #[test]
   fn video_quest_runs_to_claim() {
      let quests = sample_quests();
      let video_id = "1001";
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      let mut now = 1_000_000u64;
      assert!(engine.add(video_id));
      engine.start(now);

      let op = engine.plan(&quests, &cfg, now).expect("enroll planned");
      let Op::Enroll { quest_id, .. } = &op else {
         panic!("expected enroll, got {op:?}");
      };
      assert_eq!(quest_id, video_id);
      assert_eq!(op.path(), "/quests/1001/enroll");
      assert_eq!(
         op.body(),
         Some(format!(
            "{{\"location\":{},\"is_targeted\":false,\"metadata_sealed\":null,\
             \"traffic_metadata_raw\":null,\"traffic_metadata_sealed\":null}}",
            engine::ENROLL_LOCATION
         ))
      );
      let events = engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now);
      assert!(events.is_empty());
      assert_eq!(engine.item(video_id).unwrap().phase, Phase::Accepting);
      assert!(engine.plan(&quests, &cfg, now + 10).is_none());

      let mut enrolled = quests.clone();
      enrolled[0].enrolled = true;
      engine.sync(&enrolled, &cfg, now);
      assert_eq!(engine.item(video_id).unwrap().phase, Phase::Running);
      assert_eq!(engine.item(video_id).unwrap().detail, "Spoofing video for Hero Wars: Alliance Mobile");

      let mut expected_pct = 0;
      for _ in 0..129 {
         now += 500;
         let op = engine.plan(&enrolled, &cfg, now).expect("progress planned");
         let Op::VideoProgress { timestamp, .. } = &op else {
            panic!("expected video progress, got {op:?}");
         };
         assert_eq!(op.path(), "/quests/1001/video-progress");
         assert_eq!(op.body(), Some(format!("{{\"timestamp\":{timestamp}}}")));
         assert!(timestamp <= &900);
         engine.on_result(&op, &HttpOutcome::Ok, &enrolled, &cfg, now);
         let item = engine.item(video_id).unwrap();
         assert_eq!(item.phase, Phase::Running);
         assert!(item.percent >= expected_pct);
         expected_pct = item.percent;
         assert!(engine.plan(&enrolled, &cfg, now + 100).is_none());
         now += u64::from(cfg.heartbeat_ms());
      }
      assert_eq!(engine.item(video_id).unwrap().percent, 99);
      assert_eq!(engine.item(video_id).unwrap().timestamp_sent, 900);

      let mut completed = enrolled.clone();
      completed[0].completed = true;
      completed[0].progress = 900.0;
      let events = engine.sync(&completed, &cfg, now);
      assert!(events.iter().any(|e| matches!(e, Event::Notify { title, .. } if title == "Quest ready to claim")));

      let op = engine.plan(&completed, &cfg, now).expect("claim planned");
      assert_eq!(op, Op::Claim {
         quest_id: video_id.to_owned(),
         traffic_metadata_sealed: None,
         platform: 0,
         location: 11,
      });
      assert_eq!(op.path(), "/quests/1001/claim-reward");
      let events = engine.on_result(&op, &HttpOutcome::Ok, &completed, &cfg, now);
      assert!(events.iter().any(|e| matches!(e, Event::Notify { title, .. } if title == "Quest claimed")));
      let mut claimed = completed.clone();
      claimed[0].claimed = true;
      let events = engine.sync(&claimed, &cfg, now);
      assert_eq!(engine.item(video_id).unwrap().phase, Phase::Claimed);
      assert_eq!(engine.history.len(), 1);
      assert!(events.is_empty());
      assert_eq!(engine.pending_count(), 0);
      assert!(!engine.has_work());
   }

   #[test]
   fn auto_claim_toggle_and_persist() {
      let mut quests = sample_quests();
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      assert!(!engine.auto_claim);
      assert!(engine.toggle_auto_claim());
      let restored = Engine::from_json(&engine.to_json()).expect("restores");
      assert!(restored.auto_claim);
      let legacy = Engine::from_json(
         "{\"running\":false,\"auto_claim\":true,\"items\":[]}",
      )
      .expect("legacy restores");
      assert!(!legacy.auto_claim);
      assert!(!engine.toggle_auto_claim());
      engine.add("1001");
      engine.start(0);
      engine.items[0].phase = Phase::Completed;
      assert!(engine.plan(&quests, &cfg, 1_000).is_none());
      assert!(engine.toggle_auto_claim());
      assert_eq!(
         engine.plan(&quests, &cfg, 1_000),
         Some(Op::Claim {
            quest_id: "1001".to_owned(),
            traffic_metadata_sealed: None,
            platform: 0,
            location: 11,
         })
      );
   }

   #[test]
   fn rate_limit_and_failures_are_handled() {
      let quests = sample_quests();
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();

      let events = engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           429,
            retry_after_ms: Some(4_000),
            message:        None,
         },
         &quests,
         &cfg,
         1_000,
      );
      assert!(matches!(events.as_slice(), [Event::Info(_)]));
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Paused);
      assert!(engine.plan(&quests, &cfg, 4_999).is_none());

      let mut now = 5_000;
      for _ in 0..MAX_ATTEMPTS {
         let op = engine.plan(&quests, &cfg, now).unwrap();
         engine.on_result(&op, &HttpOutcome::Network("offline".to_owned()), &quests, &cfg, now);
         now += 60_000;
      }
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Failed);
      assert_eq!(item.detail, "Network error");
      assert!(engine.last_error.is_some());
      assert!(engine.plan(&quests, &cfg, now).is_none());

      engine.reset_failed();
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Paused);
      assert!(engine.plan(&quests, &cfg, now).is_some());
   }

   #[test]
   fn stop_pauses_and_start_resumes() {
      let quests = sample_quests();
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 0);
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Accepting);
      assert_eq!(engine.running_count(), 1);
      engine.stop();
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Paused);
      assert_eq!(engine.running_count(), 0);
      assert_eq!(engine.to_accept_count(), 1);
      assert!(engine.plan(&quests, &cfg, 10_000).is_none());
      engine.start(10_000);
      assert!(engine.plan(&quests, &cfg, 10_000).is_some());
   }

   #[test]
   fn concurrency_limits_extra_quests() {
      let mut quests = sample_quests();
      quests[0].enrolled = true;
      let mut second = quests[0].clone();
      second.id = "2001".to_owned();
      second.name = "Second Video".to_owned();
      second.progress = 0.0;
      quests.push(second);

      let mut cfg = Config::default();
      cfg.set("videoConcurrency", SettingValue::Number(1.0));
      let mut engine = Engine::default();
      engine.add("1001");
      engine.add("2001");
      engine.start(0);

      let op = engine.plan(&quests, &cfg, 0).expect("first quest progresses");
      assert_eq!(op.quest_id(), "1001");
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 0);

      let mut cfg2 = Config::default();
      cfg2.set("videoConcurrency", SettingValue::Number(2.0));
      let mut engine2 = Engine::default();
      engine2.add("2001");
      engine2.start(0);
      assert!(engine2.plan(&quests, &cfg2, 0).is_some());
   }

   #[test]
   fn completed_quest_hints_claim_in_discord_and_clear_failed_drops_items() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      let mut completed = quests.clone();
      completed[0].completed = true;
      completed[0].progress = 900.0;
      let events = engine.sync(&completed, &cfg, 0);
      assert!(matches!(events.as_slice(), [Event::Notify { .. }]));
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Completed);
      assert!(engine.plan(&completed, &cfg, 0).is_none());
      engine.start(0);
      let op = engine.plan(&completed, &cfg, 0).expect("claim planned");
      assert_eq!(op.path(), "/quests/1001/claim-reward");
      let mut claimed = completed.clone();
      claimed[0].claimed = true;
      engine.sync(&claimed, &cfg, 100);
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Claimed);
      assert!(!engine.has_failed());
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();
      for attempt in 0..3 {
         engine.on_result(
            &op.clone(),
            &HttpOutcome::Status {
               code:           500,
               retry_after_ms: None,
               message:        Some("Internal Server Error".to_owned()),
            },
            &quests,
            &cfg,
            attempt * 100_000,
         );
      }
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Failed);
      assert!(engine.has_failed());
      engine.clear_failed();
      assert!(!engine.has_failed());
      assert!(engine.items.is_empty());
   }

   #[test]
   fn scheduler_and_single_mode_shape_the_order() {
      let mut quests = sample_quests();
      quests[0].enrolled = true;
      let mut game = quests[1].clone();
      game.id = "2002".to_owned();
      game.enrolled = false;
      quests.push(game);

      let mut engine = Engine::default();
      engine.add("2002");
      engine.add("1001");
      engine.start(0);

      let op = engine.plan(&quests, &Config::default(), 0).expect("video first");
      assert_eq!(op.quest_id(), "1001");
      let mut cfg = Config::default();
      cfg.set("queuePreference", SettingValue::Text("games".to_owned()));
      let mut engine = Engine::default();
      engine.add("2002");
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).expect("game first");
      assert_eq!(op.quest_id(), "2002");
   }

   #[test]
   fn settings_schema_matches_the_lean_settings_set() {
      use SettingValue::{ Bool, Number, Text };

      let expected: &[(&str, SettingValue)] = &[
         ("showNotifications", Bool(true)),
         ("queuePreference", Text("videos".to_owned())),
         ("autoEnrollQuests", Bool(true)),
         ("activityHeartbeat", Text("fast".to_owned())),
         ("videoConcurrency", Number(2.0)),
         ("gameConcurrency", Number(1.0)),
         ("debugMode", Bool(false)),
      ];

      let cfg = Config::default();
      assert_eq!(expected.len(), SETTING_DEFS.len(), "SETTING_DEFS row count");
      for (key, value) in expected {
         assert_eq!(&cfg.get(key), value, "default for {key}");
         assert!(SETTING_DEFS.iter().any(|def| def.key == *key), "missing Settings row for {key}");
      }
      for def in SETTING_DEFS {
         assert!(expected.iter().any(|(key, _)| *key == def.key), "unexpected Settings row {}", def.key);
      }

      let mut cfg = Config::default();
      assert!(cfg.set("showNotifications", Bool(false)));
      assert_eq!(cfg.get("showNotifications"), Bool(false));
      assert!(cfg.set("debugMode", Bool(true)));
      assert_eq!(cfg.get("debugMode"), Bool(true));
      assert!(cfg.set("queuePreference", Text("mixed".to_owned())));
      assert_eq!(cfg.get("queuePreference"), Text("mixed".to_owned()));
      assert!(cfg.set("activityHeartbeat", Text("slow".to_owned())));
      assert_eq!(cfg.get("activityHeartbeat"), Text("slow".to_owned()));
      assert!(cfg.set("videoConcurrency", Number(3.0)));
      assert_eq!(cfg.get("videoConcurrency"), Number(3.0));
      assert!(cfg.set("gameConcurrency", Number(2.0)));
      assert_eq!(cfg.get("gameConcurrency"), Number(2.0));
   }

   #[test]
   fn game_heartbeat_runs_then_stalls_and_terminal_result_fails() {
      let mut quests = sample_quests();
      quests[1].application_id = "42".to_owned();
      let game_id = "1002";
      let cfg = Config::default();
      let mut engine = Engine::default();
      let mut now = 0u64;
      assert!(engine.add(game_id));
      engine.start(now);

      let op = engine.plan(&quests, &cfg, now).expect("heartbeat planned");
      let Op::GameHeartbeat { application_id, terminal, .. } = &op else {
         panic!("expected game heartbeat, got {op:?}");
      };
      assert!(!terminal);
      assert_eq!(application_id, "42");
      assert_eq!(op.path(), "/quests/1002/heartbeat");
      assert_eq!(
         op.body(),
         Some("{\"application_id\":\"42\",\"terminal\":false}".to_owned())
      );
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now);
      assert_eq!(
         engine.item(game_id).unwrap().next_at_ms,
         now + engine::PLAY_HEARTBEAT_MS
      );

      now += engine::PLAY_GRACE_MS + 1;
      let op = engine.plan(&quests, &cfg, now).expect("terminal heartbeat planned");
      let Op::GameHeartbeat { terminal, .. } = &op else {
         panic!("expected game heartbeat, got {op:?}");
      };
      assert!(terminal);
      assert_eq!(engine.item(game_id).unwrap().detail, "Discord stopped counting progress");
      let events = engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now);
      assert_eq!(engine.item(game_id).unwrap().phase, Phase::Failed);
      assert!(matches!(events.as_slice(), [Event::Toast(_)]));
   }

   #[test]
   fn activity_heartbeat_waits_for_a_channel_and_uses_its_cadence() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].task = TaskKind::Activity;
      quests[0].task_key = "PLAY_ACTIVITY".to_owned();
      quests[0].required_seconds = 300;
      quests[0].enrolled = true;
      quests[0].progress = 0.0;

      let mut cfg = Config::default();
      cfg.set("activityHeartbeat", SettingValue::Text("normal".to_owned()));
      let mut engine = Engine::default();
      let now = 1_000u64;
      engine.add("1001");
      engine.start(now);

      let op = engine.plan(&quests, &cfg, now).expect("channel lookup planned");
      assert_eq!(op, Op::ListChannels);
      assert!(op.is_read());
      assert_eq!(op.path(), "/users/@me/channels");
      assert_eq!(op.body(), None);

      engine.set_activity_channel(Some("555".to_owned()));
      assert!(engine.plan(&quests, &cfg, now).is_none());
      let op = engine
         .plan(&quests, &cfg, now + 2_000)
         .expect("activity heartbeat planned");
      let Op::ActivityHeartbeat { stream_key, terminal, .. } = &op else {
         panic!("expected activity heartbeat, got {op:?}");
      };
      assert_eq!(stream_key, "call:555:1");
      assert!(!terminal);
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now + 2_000);
      assert_eq!(engine.item("1001").unwrap().next_at_ms, now + 2_000 + 2_000);
   }

   #[test]
   fn enroll_body_echoes_traffic_metadata() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].traffic_metadata_raw = Some("{\"a\":1}".to_owned());
      quests[0].traffic_metadata_sealed = Some("\"sealed\"".to_owned());
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).expect("enroll planned");
      assert_eq!(
         op.body(),
         Some(format!(
            "{{\"location\":{},\"is_targeted\":false,\"metadata_sealed\":null,\
             \"traffic_metadata_raw\":{{\"a\":1}},\"traffic_metadata_sealed\":\"sealed\"}}",
            engine::ENROLL_LOCATION
         ))
      );
   }

   #[test]
   fn claim_body_carries_platform_location_targeting_and_sealed_metadata() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].traffic_metadata_sealed = Some("\"sealed\"".to_owned());
      let mut completed = quests.clone();
      completed[0].completed = true;
      completed[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&completed, &cfg, 0);
      let op = engine.plan(&completed, &cfg, 0).expect("claim planned");
      assert_eq!(op.path(), "/quests/1001/claim-reward");
      assert_eq!(
         op.body(),
         Some(format!(
            "{{\"platform\":{},\"location\":{},\"is_targeted\":false,\
             \"metadata_sealed\":null,\"traffic_metadata_sealed\":\"sealed\"}}",
            0,
            engine::ENROLL_LOCATION
         ))
      );
   }

   #[test]
   fn not_found_drops_the_item_and_bad_request_fails_it() {
      let quests = sample_quests();
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();
      let events = engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           404,
            retry_after_ms: None,
            message:        Some("Unknown Quest".to_owned()),
         },
         &quests,
         &cfg,
         0,
      );
      assert!(engine.item("1001").is_none());
      assert!(matches!(events.as_slice(), [Event::Info(_)]));
      assert_eq!(
         engine.last_error.as_deref(),
         Some("Hero Wars: Alliance Mobile: quest is no longer available")
      );

      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();
      let events = engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           400,
            retry_after_ms: None,
            message:        Some("Invalid Form Body".to_owned()),
         },
         &quests,
         &cfg,
         0,
      );
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Failed);
      assert_eq!(item.detail, "enroll failed: HTTP 400: Invalid Form Body");
      assert!(matches!(events.as_slice(), [Event::Toast(_)]));
   }

   #[test]
   fn rate_limit_wait_is_clamped_to_one_second() {
      let quests = sample_quests();
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).unwrap();
      let events = engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           429,
            retry_after_ms: Some(100),
            message:        None,
         },
         &quests,
         &cfg,
         0,
      );
      assert!(matches!(events.as_slice(), [Event::Info(_)]));
      assert_eq!(engine.item("1001").unwrap().next_at_ms, 1_000);
      assert!(engine.plan(&quests, &cfg, 999).is_none());
   }

   #[test]
   fn claim_marks_the_reward_claimed() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      let now = 0u64;
      engine.add("1001");
      engine.start(now);
      engine.sync(&quests, &cfg, now);

      let op = engine.plan(&quests, &cfg, now).expect("claim planned");
      assert!(matches!(op, Op::Claim { .. }));
      let events = engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now);
      assert!(matches!(events.as_slice(), [Event::Notify { .. }]));
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Claimed);
      assert!(engine.plan(&quests, &cfg, now + 10_000).is_none());
      assert_eq!(engine.history.len(), 1);
   }

   #[test]
   fn enroll_backoff_doubles_and_resets_once_enrolled() {
      let quests = sample_quests();
      let cfg = Config::default();
      let mut engine = Engine::default();
      let mut now = 0u64;
      engine.add("1001");
      engine.start(now);

      let mut expected = engine::ENROLL_RETRY_BASE_MS;
      for _ in 0..5 {
         let op = engine.plan(&quests, &cfg, now).expect("enroll planned");
         assert!(matches!(op, Op::Enroll { .. }));
         engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, now);
         let item = engine.item("1001").unwrap();
         assert_eq!(item.phase, Phase::Accepting);
         assert_eq!(item.next_at_ms, now + expected);
         assert!(engine.plan(&quests, &cfg, now + expected - 1).is_none());
         now += expected.max(engine::ENROLL_SPACING_MS);
         expected = (expected * 2).min(engine::ENROLL_RETRY_MAX_MS);
      }
      assert_eq!(engine.item("1001").unwrap().enroll_attempts, 5);

      let mut enrolled = quests;
      enrolled[0].enrolled = true;
      engine.sync(&enrolled, &cfg, now);
      let item = engine.item("1001").unwrap();
      assert_eq!(item.enroll_attempts, 0);
      assert_eq!(item.phase, Phase::Running);
   }

   #[test]
   fn captcha_pauses_for_five_minutes() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);

      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      assert!(matches!(op, Op::Claim { .. }));
      engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           400,
            retry_after_ms: None,
            message:        Some("captcha required".to_owned()),
         },
         &quests,
         &cfg,
         0,
      );
      let events = engine.on_captcha("1001", 0);
      assert!(matches!(events.as_slice(), [Event::Info(_)]));
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.next_at_ms, engine::CAPTCHA_PAUSE_MS);
      engine.sync(&quests, &cfg, 1);
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.next_at_ms, engine::CAPTCHA_PAUSE_MS);
      assert_eq!(item.claim_attempts, 0);
      assert!(engine.plan(&quests, &cfg, engine::CAPTCHA_PAUSE_MS - 1).is_none());
      assert!(matches!(
         engine.plan(&quests, &cfg, engine::CAPTCHA_PAUSE_MS),
         Some(Op::Claim { .. })
      ));
   }

   #[test]
   fn bare_enrolled_and_per_task_completed_at_are_read() {
      let body = r#"{
         "quests": [{
            "id": "3001",
            "config": {
               "messages": { "quest_name": "Status Shapes" },
               "task_config_v2": { "tasks": { "WATCH_VIDEO": { "seconds": 300 } } }
            },
            "user_status": {
               "enrolled": true,
               "progress": { "WATCH_VIDEO": { "value": 120, "completedAt": 1234 } }
            }
         }]
      }"#;
      let quests = parse_quests(body).expect("parses");
      assert!(quests[0].enrolled);
      assert!(quests[0].completed);
      assert_eq!(quests[0].progress, 120.0);

      let mut quest = quests[0].clone();
      quest.enrolled = false;
      quest.completed = false;
      let response = Json::parse(
         r#"{"enrolled":true,"progress":{"WATCH_VIDEO":{"value":120,"completed_at":1234}}}"#,
      )
      .unwrap();
      assert!(quest.apply_status(&response));
      assert!(quest.enrolled);
      assert!(quest.completed);
   }

   #[test]
   fn completed_game_sends_one_terminal_heartbeat() {
      let mut quests = sample_quests();
      let game_id = "1002";
      quests[1].application_id = "42".to_owned();
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add(game_id);
      engine.start(10_000);

      let op = engine.plan(&quests, &cfg, 10_000).expect("heartbeat planned");
      assert!(matches!(op, Op::GameHeartbeat { terminal: false, .. }));
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 10_000);

      let mut completed = quests;
      completed[1].completed = true;
      engine.sync(&completed, &cfg, 20_000);
      assert_eq!(engine.item(game_id).unwrap().phase, Phase::Completed);

      let op = engine.plan(&completed, &cfg, 20_000).expect("terminal planned");
      assert!(matches!(op, Op::GameHeartbeat { terminal: true, .. }));
      let events = engine.on_result(&op, &HttpOutcome::Ok, &completed, &cfg, 20_000);
      assert!(events.is_empty());
      assert_eq!(engine.item(game_id).unwrap().phase, Phase::Completed);
      let op = engine.plan(&completed, &cfg, 60_000).expect("claim planned");
      assert!(matches!(op, Op::Claim { .. }));
      let events = engine.on_result(&op, &HttpOutcome::Ok, &completed, &cfg, 60_000);
      assert!(matches!(events.as_slice(), [Event::Notify { .. }]));
      assert_eq!(engine.item(game_id).unwrap().phase, Phase::Claimed);
      assert!(engine.plan(&completed, &cfg, 70_000).is_none());
   }

   #[test]
   fn scheduler_keeps_a_game_active_before_videos() {
      let mut quests = sample_quests();
      quests[0].enrolled = true;
      let mut game = quests[1].clone();
      game.id = "2002".to_owned();
      game.enrolled = false;
      quests.push(game);

      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("2002");
      engine.add("1001");
      engine.start(0);

      let op = engine.plan(&quests, &cfg, 0).expect("video planned first");
      assert_eq!(op.quest_id(), "1001");
      assert!(matches!(op, Op::VideoProgress { .. }));
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 0);

      let mut cfg = Config::default();
      cfg.set("queuePreference", SettingValue::Text("games".to_owned()));
      let mut engine = Engine::default();
      engine.add("2002");
      engine.add("1001");
      engine.start(0);
      let op = engine.plan(&quests, &cfg, 0).expect("game planned first");
      assert_eq!(op.quest_id(), "2002");
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("video planned alongside");
      assert_eq!(op.quest_id(), "1001");
      assert!(matches!(op, Op::VideoProgress { .. }));
   }

   #[test]
   fn expired_quests_are_skipped_and_dropped() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].expires_at_ms = Some(1_000);
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);

      assert!(engine.plan(&quests, &cfg, 0).is_some());
      assert!(engine.plan(&quests, &cfg, 2_000).is_none());
      assert!(engine.sync(&quests, &cfg, 2_000).is_empty());
      assert!(engine.items.is_empty());

      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      assert!(engine.sync(&[], &cfg, 0).is_empty());
      assert!(engine.items.is_empty());
   }

   #[test]
   fn restart_drops_failed_items_and_keeps_the_run_flag() {
      let mut engine = Engine::default();
      engine.add("1001");
      engine.add("1002");
      engine.items[0].phase = Phase::Failed;
      engine.running = true;
      let restored = Engine::from_json(&engine.to_json()).expect("restores");
      assert!(restored.running);
      assert_eq!(restored.items.len(), 1);
      assert_eq!(restored.items[0].quest_id, "1002");
   }

   #[test]
   fn card_button_states_follow_quest_and_slot_state() {
      let mut quests = sample_quests();
      quests.truncate(1);
      let cfg = Config::default();
      let engine = Engine::default();

      assert_eq!(
         engine.card_action(&quests[0], &quests, &cfg),
         CardAction::StartQuestFirst
      );

      quests[0].enrolled = true;
      assert_eq!(
         engine.card_action(&quests[0], &quests, &cfg),
         CardAction::AutoComplete
      );

      let mut unknown = quests[0].clone();
      unknown.task = TaskKind::Unknown;
      assert_eq!(
         engine.card_action(&unknown, &quests, &cfg),
         CardAction::Unsupported
      );
      let mut stream = quests[0].clone();
      stream.task = TaskKind::Stream;
      assert_eq!(
         engine.card_action(&stream, &quests, &cfg),
         CardAction::Unsupported
      );

      let mut second_video = quests[0].clone();
      second_video.id = "2001".to_owned();
      second_video.name = "Second Video".to_owned();
      quests.push(second_video);
      let mut game = quests[0].clone();
      game.id = "3001".to_owned();
      game.name = "A Game".to_owned();
      game.task = TaskKind::Play;
      game.task_key = "PLAY_ON_DESKTOP".to_owned();
      quests.push(game);

      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      engine.items[0].phase = Phase::Running;

      assert_eq!(
         engine.card_action(&quests[1], &quests, &cfg),
         CardAction::AutoComplete
      );
      assert_eq!(
         engine.card_action(&quests[2], &quests, &cfg),
         CardAction::AutoComplete
      );

      let mut third_video = quests[0].clone();
      third_video.id = "4001".to_owned();
      third_video.name = "Third Video".to_owned();
      quests.push(third_video);
      engine.add("2001");
      engine.items[1].phase = Phase::Running;
      assert_eq!(
         engine.card_action(&quests[3], &quests, &cfg),
         CardAction::QueueIt
      );
      assert_eq!(
         engine.card_action(&quests[0], &quests, &cfg),
         CardAction::AutoComplete
      );
      assert_eq!(
         engine.card_action(&quests[1], &quests, &cfg),
         CardAction::AutoComplete
      );

      engine.add("3001");
      let game_item = engine
         .items
         .iter_mut()
         .find(|item| item.quest_id == "3001")
         .expect("game item");
      game_item.phase = Phase::Running;
      assert_eq!(
         engine.card_action(&quests[3], &quests, &cfg),
         CardAction::QueueIt
      );
      assert_eq!(
         engine.card_action(&quests[2], &quests, &cfg),
         CardAction::AutoComplete
      );
   }

   #[test]
   fn claim_route_uses_desktop_quest_home() {
      let body = r#"{
         "quests": [
            {
               "id": "4001",
               "config": {
                  "rewards_config": {
                     "platforms": [2, 1],
                     "rewards": [{ "type": 1, "messages": { "name": "Code" } }]
                  }
               }
            },
            {
               "id": "4002",
               "config": {
                  "rewards_config": {
                     "platforms": [4, 0],
                     "rewards": [{ "type": 4, "orb_quantity": 10 }]
                  }
               }
            },
            {
               "id": "4003",
               "config": {
                  "rewards_config": {
                     "platforms": [1],
                     "rewards": [{ "type": 2, "messages": { "name": "Item" } }]
                  }
               }
            }
         ]
      }"#;
      let quests = parse_quests(body).expect("parses");
      assert_eq!((quests[0].claim_platform, quests[0].claim_location), (0, 11));
      assert_eq!((quests[1].claim_platform, quests[1].claim_location), (0, 11));
      assert_eq!((quests[2].claim_platform, quests[2].claim_location), (0, 11));
   }

   #[test]
   fn claim_failure_retries_after_completion_race() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      assert!(matches!(op, Op::Claim { .. }));

      engine.on_result(
         &op,
         &HttpOutcome::Status {
            code:           403,
            retry_after_ms: None,
            message:        Some("Unknown Message".to_owned()),
         },
         &quests,
         &cfg,
         1_000,
      );
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.next_at_ms, 1_000 + engine::CLAIM_RETRY_MS);
      assert!(engine.plan(&quests, &cfg, 1_000 + engine::CLAIM_RETRY_MS - 1).is_none());
      assert!(matches!(
         engine.plan(&quests, &cfg, 1_000 + engine::CLAIM_RETRY_MS),
         Some(Op::Claim { .. })
      ));
   }

   #[test]
   fn unconfirmed_claim_resets_for_retry() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      engine.on_result(&op, &HttpOutcome::Ok, &quests, &cfg, 1_000);
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Claimed);

      engine.sync(&quests, &cfg, 2_000);
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.claim_attempts, 0);
      assert_eq!(item.next_at_ms, 2_000 + engine::CLAIM_RETRY_MS);
   }

   #[test]
   fn exhausted_claim_attempts_keep_retrying_every_thirty_seconds() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let mut now = 0u64;
      for attempt in 0..3 {
         let op = engine.plan(&quests, &cfg, now).expect("claim planned");
         engine.on_result(
            &op,
            &HttpOutcome::Status {
               code: 403,
               retry_after_ms: None,
               message: Some("Unknown Message".to_owned()),
            },
            &quests,
            &cfg,
            now,
         );
         now += if attempt < 2 { engine::CLAIM_RETRY_MS } else { 0 };
      }
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.claim_attempts, 0);
      assert_eq!(item.next_at_ms, now + engine::CLAIM_RETRY_PAUSE_MS);
      assert!(engine.plan(&quests, &cfg, now + engine::CLAIM_RETRY_PAUSE_MS - 1).is_none());
      assert!(matches!(
         engine.plan(&quests, &cfg, now + engine::CLAIM_RETRY_PAUSE_MS),
         Some(Op::Claim { .. })
      ));
   }

   #[test]
   fn reset_failed_rearms_claim_retries() {
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      engine.items[0].phase = Phase::Failed;
      engine.items[0].claim_attempts = 3;
      engine.reset_failed();
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Paused);
      assert_eq!(item.claim_attempts, 0);
      assert_eq!(item.next_at_ms, 0);
   }

   #[test]
   fn failed_claim_recovers_when_server_shows_claimed() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      engine.items[0].phase = Phase::Failed;

      engine.sync(&quests, &cfg, 1_000);
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Failed);

      quests[0].claimed = true;
      engine.sync(&quests, &cfg, 2_000);
      assert_eq!(engine.item("1001").unwrap().phase, Phase::Claimed);
   }

   #[test]
   fn claim_network_failure_keeps_retrying() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      engine.on_result(
         &op,
         &HttpOutcome::Network("network error".to_owned()),
         &quests,
         &cfg,
         0,
      );
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.next_at_ms, engine::CLAIM_RETRY_MS);
      assert!(engine.plan(&quests, &cfg, engine::CLAIM_RETRY_MS).is_some());
   }

   #[test]
   fn captcha_pause_keeps_completed_claim_pending() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      engine.on_captcha("1001", 1_000);
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.next_at_ms, 1_000 + engine::CAPTCHA_PAUSE_MS);
      assert!(engine.plan(&quests, &cfg, 1_000 + engine::CAPTCHA_PAUSE_MS).is_some());
   }

   #[test]
   fn start_rearms_completed_claims() {
      let mut engine = Engine::default();
      engine.add("1001");
      engine.items[0].phase = Phase::Completed;
      engine.items[0].claim_attempts = 3;
      engine.items[0].next_at_ms = u64::MAX;
      engine.start(5_000);
      let item = engine.item("1001").unwrap();
      assert_eq!(item.claim_attempts, 0);
      assert_eq!(item.next_at_ms, 5_000);
   }

   #[test]
   fn persisted_detail_survives_reload() {
      let mut engine = Engine::default();
      engine.add("1001");
      engine.items[0].phase = Phase::Completed;
      engine.items[0].detail = "Claim not confirmed, retrying".to_owned();
      let restored = Engine::from_json(&engine.to_json()).expect("restores");
      assert_eq!(restored.items[0].detail, "Claim not confirmed, retrying");
   }

   #[test]
   fn claim_rejected_10008_tries_alternate_location_then_asks_for_manual_claim() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      let Op::Claim { location, .. } = op else {
         panic!("expected claim");
      };
      assert_eq!(location, quests[0].claim_location);
      engine.on_result(
         &op,
         &HttpOutcome::Rejected {
            code: 10_008,
            message: "Unknown Message".to_owned(),
         },
         &quests,
         &cfg,
         0,
      );
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Completed);
      assert_eq!(item.claim_location, Some(25));
      assert_eq!(item.detail, "Claim rejected, trying alternate route");
      let retry_at = engine::CLAIM_REJECT_SPACING_MS;
      assert!(engine.plan(&quests, &cfg, retry_at - 1).is_none());
      let retry = engine.plan(&quests, &cfg, retry_at).expect("alternate claim planned");
      let Op::Claim { location, .. } = retry else {
         panic!("expected claim retry");
      };
      assert_eq!(location, 25);
      engine.on_result(
         &retry,
         &HttpOutcome::Rejected {
            code: 10_008,
            message: "Unknown Message".to_owned(),
         },
         &quests,
         &cfg,
         retry_at,
      );
      assert!(engine.item("1001").is_none());
      assert!(engine.plan(&quests, &cfg, 1_000_000).is_none());
      engine.toggle_auto_claim();
      engine.toggle_auto_claim();
      assert!(engine.item("1001").is_none());
      assert!(engine.plan(&quests, &cfg, 1_000_000).is_none());
   }

   #[test]
   fn claim_already_claimed_260010_marks_claimed() {
      let mut quests = sample_quests();
      quests.truncate(1);
      quests[0].enrolled = true;
      quests[0].completed = true;
      quests[0].progress = 900.0;
      let cfg = Config::default();
      let mut engine = Engine::default();
      engine.auto_claim = true;
      engine.add("1001");
      engine.start(0);
      engine.sync(&quests, &cfg, 0);
      let op = engine.plan(&quests, &cfg, 0).expect("claim planned");
      engine.on_result(
         &op,
         &HttpOutcome::Rejected {
            code: 26_0010,
            message: "Already claimed".to_owned(),
         },
         &quests,
         &cfg,
         0,
      );
      let item = engine.item("1001").unwrap();
      assert_eq!(item.phase, Phase::Claimed);
      assert_eq!(item.detail, "Reward claimed");
   }

   #[test]
   fn console_and_mobile_play_tasks_are_unsupported() {
      let body = r#"{
         "quests": [
            {
               "id": "5001",
               "config": {
                  "task_config_v2": {
                     "tasks": {
                        "PLAY_ON_XBOX": { "seconds": 900, "applications": [{ "id": "1515195453799665706" }] }
                     }
                  }
               }
            },
            {
               "id": "5002",
               "config": {
                  "task_config_v2": {
                     "tasks": {
                        "PLAY_ON_DESKTOP": { "seconds": 900, "applications": [{ "id": "1515195453799665706" }] }
                     }
                  }
               }
            },
            {
               "id": "5003",
               "config": {
                  "task_config_v2": {
                     "tasks": {
                        "PLAY_ON_MOBILE": { "seconds": 900, "applications": [{ "id": "1515195453799665706" }] }
                     }
                  }
               }
            }
         ]
      }"#;
      let quests = parse_quests(body).expect("parses");
      assert_eq!(quests[0].task, TaskKind::Unknown);
      assert!(!quests[0].spoofable());
      assert!(!quests[0].addable());
      assert_eq!(quests[1].task, TaskKind::Play);
      assert!(quests[1].spoofable());
      assert_eq!(quests[2].task, TaskKind::Unknown);
      assert!(!quests[2].spoofable());
   }

   #[test]
   fn claim_route_reads_camel_case_rewards_config() {
      let body = r#"{
         "quests": [
            {
               "id": "4009",
               "config": {
                  "rewardsConfig": {
                     "platforms": [2, 0],
                     "rewards": [{ "type": 1, "messages": { "name": "Code" } }]
                  }
               }
            }
         ]
      }"#;
      let quests = parse_quests(body).expect("parses");
      assert_eq!(quests[0].claim_platform, 0);
      assert_eq!(quests[0].claim_location, 11);
   }

   #[test]
   fn claim_route_treats_untyped_reward_as_reward_code() {
      let body = r#"{
         "quests": [
            {
               "id": "4010",
               "config": {
                  "rewards_config": {
                     "platforms": [4, 0],
                     "rewards": [{ "orb_quantity": 50 }]
                  }
               }
            }
         ]
      }"#;
      let quests = parse_quests(body).expect("parses");
      assert_eq!(quests[0].claim_platform, 0);
      assert_eq!(quests[0].claim_location, 11);
   }
}
