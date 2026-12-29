//! Задания от жителей. Присесть + правый клик по жителю: пустой рукой
//! показывает задание, с нужным предметом в руке сдаёт всю стопку.

use mod_api::{
    self, AttachmentCodec, AttachmentError, AttachmentType, Compound, EntityInteractEvent, Hand,
    Holder, Hooks, HostSide, Identifier, InteractionResult, ItemStack, PlayerRef, ServerHost, Tag, Text,
};

/// [сдано заданий фермера, прогресс, сдано заданий кузнеца, прогресс]
static PROGRESS: AttachmentType<[i32; 4]> = AttachmentType {
    namespace: "village_quests",
    name: "progress",
    default: || [0; 4],
    codec: Some(AttachmentCodec {
        encode: |v| {
            Ok([
                ("farm_done".into(), Tag::Int(v[0])),
                ("farm_have".into(), Tag::Int(v[1])),
                ("smith_done".into(), Tag::Int(v[2])),
                ("smith_have".into(), Tag::Int(v[3])),
            ]
            .into())
        },
        decode: |data: &Compound| {
            let read = |key: &str| match data.get(&key.into()) {
                Some(Tag::Int(n)) => Ok(*n),
                _ => Err(AttachmentError::Decode),
            };
            Ok([
                read("farm_done")?,
                read("farm_have")?,
                read("smith_done")?,
                read("smith_have")?,
            ])
        },
    }),
    copy_on_death: true,
    sync: false,
};

const RANKS: [&str; 4] = ["Новичок", "Помощник", "Мастер", "Легенда"];
const AMOUNTS: [i32; 4] = [16, 64, 256, 1000];

struct Line {
    slot: usize,
    item: &'static str,
    title: &'static str,
    rewards: [(&'static str, u32); 4],
}

const FARM: Line = Line {
    slot: 0,
    item: "minecraft:wheat",
    title: "пшеница",
    rewards: [
        ("minecraft:bread", 8),
        ("minecraft:emerald", 8),
        ("minecraft:golden_carrot", 32),
        ("minecraft:diamond", 16),
    ],
};

const SMITH: Line = Line {
    slot: 2,
    item: "minecraft:iron_ingot",
    title: "железные слитки",
    rewards: [
        ("minecraft:emerald", 4),
        ("minecraft:iron_pickaxe", 1),
        ("minecraft:diamond", 12),
        ("minecraft:netherite_ingot", 1),
    ],
};

fn line_for(profession: &str) -> Option<&'static Line> {
    match profession {
        "minecraft:farmer" => Some(&FARM),
        "minecraft:toolsmith" | "minecraft:weaponsmith" | "minecraft:armorer" => Some(&SMITH),
        _ => None,
    }
}

#[derive(Default)]
struct VillageQuests;

#[mod_api::horizon_mod]
impl Hooks for VillageQuests {
    fn entity_interact(
        &self,
        side: HostSide<'_>,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else {
            return None;
        };
        if event.kind != "minecraft:villager" || event.hand != Hand::Main {
            return None;
        }
        let player = host.players().acting_player()?;
        if player.is_secondary_use_active(host) != Some(true) {
            return None;
        }
        let entity = event.entity_ref(host)?;
        let merchant = host.merchant(entity)?;
        let line = line_for(&merchant.profession(host)?)?;
        match talk(host, player, line) {
            Ok(true) => Some(InteractionResult::Success),
            Ok(false) => None,
            Err(error) => {
                say(host, player, &format!("Ошибка заданий: {error:?}"));
                Some(InteractionResult::Fail)
            }
        }
    }
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, text: &str) {
    let _ = player.tell(host, Text::literal(text));
}

fn talk(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    line: &Line,
) -> Result<bool, AttachmentError> {
    let Some(slot) = player.selected_slot(host) else {
        return Ok(false);
    };
    let held = player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .find(|(index, _)| *index as usize == slot)
        .map(|(_, stack)| stack);

    let holder = Holder::Player(player.uuid());
    let mut data = PROGRESS.get(host, holder)?;
    let done = data[line.slot].max(0) as usize;
    let tier = done.min(RANKS.len() - 1);
    let need = AMOUNTS[tier];
    let have = data[line.slot + 1];

    let Some(stack) = held else {
        say(
            host,
            player,
            &format!(
                "[{}] Задание: {} {have}/{need}. Возьми их в руку, присядь и нажми на меня.",
                RANKS[tier], line.title
            ),
        );
        return Ok(true);
    };
    if stack.item().id(host) != line.item {
        return Ok(false);
    }

    let take = stack.count().min((need - have).max(0) as u32);
    let rest = if take == stack.count() {
        None
    } else {
        let left = stack.count() - take;
        stack.shrink(take).filter(|s| s.count() == left)
    };
    if player
        .set_inventory_slot(host, slot as u32, rest)
        .is_err()
    {
        return Ok(false);
    }

    let have = have + take as i32;
    if have < need {
        data[line.slot + 1] = have;
        PROGRESS.set(host, holder, data)?;
        say(host, player, &format!("Принято: {have}/{need}."));
        return Ok(true);
    }

    data[line.slot] += 1;
    data[line.slot + 1] = 0;
    PROGRESS.set(host, holder, data)?;
    let (item, count) = line.rewards[tier];
    if let Some(reward) = Identifier::parse(item)
        .ok()
        .and_then(|id| host.item_key(&id))
        .and_then(|key| ItemStack::new(key, count))
    {
        let _ = player.give_stack(host, reward);
    }
    say(host, player, "Задание выполнено! Вот твоя награда.");
    Ok(true)
}
