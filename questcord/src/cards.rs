
use questcord_core::{
   CardAction,
   Config,
   Engine,
   Quest,
};
use crate::sunbird::plugin::{
   log::{
      self,
      Level,
   },
   ui::{
      Button,
      ButtonStyle,
      Component,
      Mounted,
      Node,
      UiError,
      mount,
   },
};
use sunbird_sdk::Slot;

const CARD_BASE: u32 = 40_000;
const MAX_CARDS: u32 = 10_000;

pub(crate) fn quest_tag(token: u32) -> u32 {
   CARD_BASE + token.min(MAX_CARDS - 1)
}

pub(crate) fn card_token(tag: u32) -> Option<u32> {
   let offset = tag.checked_sub(CARD_BASE)?;
   (offset < MAX_CARDS).then_some(offset)
}

struct CardButton {
   token:      u32,
   quest_id:   String,
   node:       Node,
   _mounted:   Mounted,
   label:      &'static str,
   disabled:   bool,
}

pub(crate) struct Cards {
   enabled:    bool,
   next_token: u32,
   buttons:    Vec<CardButton>,
}

fn component(action: CardAction) -> Component {
   Component::Button(Button {
      label:    action.label().to_owned(),
      icon:     None,
      style:    ButtonStyle::Secondary,
      active:   false,
      disabled: !action.enabled(),
   })
}

impl CardButton {
   fn mount(token: u32, quest_id: &str, action: CardAction) -> Result<Self, UiError> {
      let node = Node::create(quest_tag(token), &component(action))?;
      let slot = format!("{}:{quest_id}", Slot::QuestCards.name());
      let mounted = mount(&slot, &node)?;
      Ok(Self {
         token,
         quest_id: quest_id.to_owned(),
         node,
         _mounted: mounted,
         label: action.label(),
         disabled: !action.enabled(),
      })
   }
}

impl Cards {
   pub(crate) const fn new() -> Self {
      Self {
         enabled:    true,
         next_token: 0,
         buttons:    Vec::new(),
      }
   }

   fn allocate_token(&mut self) -> Option<u32> {
      for _ in 0..MAX_CARDS {
         let token = self.next_token;
         self.next_token = (self.next_token + 1) % MAX_CARDS;
         if self.buttons.iter().all(|button| button.token != token) {
            return Some(token);
         }
      }
      None
   }

   pub(crate) fn quest_for(&self, token: u32) -> Option<&str> {
      self
         .buttons
         .iter()
         .find(|button| button.token == token)
         .map(|button| button.quest_id.as_str())
   }

   pub(crate) fn sync(&mut self, engine: &Engine, quests: &[Quest], cfg: &Config, now_ms: u64) {
      if !self.enabled {
         return;
      }
      let desired = quests
         .iter()
         .filter(|quest| !quest.completed && !quest.claimed && !quest.expired(now_ms))
         .map(|quest| (quest.id.as_str(), engine.card_action(quest, quests, cfg)))
         .collect::<Vec<_>>();

      self
         .buttons
         .retain(|button| desired.iter().any(|(id, _)| *id == button.quest_id));

      for button in &mut self.buttons {
         let Some((_, action)) = desired
            .iter()
            .find(|(id, _)| *id == button.quest_id)
            .copied()
         else {
            continue;
         };
         if button.label == action.label() && button.disabled == !action.enabled() {
            continue;
         }
         match button.node.update(&component(action)) {
            Ok(()) => {
               button.label = action.label();
               button.disabled = !action.enabled();
            },
            Err(err) => log::write(
               Level::Warn,
               &format!("Questcord: quest card button update failed: {}", err.name()),
            ),
         }
      }

      for (quest_id, action) in desired {
         if self
            .buttons
            .iter()
            .any(|button| button.quest_id == quest_id)
         {
            continue;
         }
         let Some(token) = self.allocate_token() else {
            break;
         };
         match CardButton::mount(token, quest_id, action) {
            Ok(button) => self.buttons.push(button),
            Err(err) => {
               self.enabled = false;
               log::write(
                  Level::Info,
                  &format!("Questcord: quest card buttons unavailable: {}", err.name()),
               );
               break;
            },
         }
      }
   }
}
