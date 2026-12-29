use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, InteractionResult,
    ItemStack, PlayerRef, ServerHost, Tag, Text, Identifier,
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

/// Called by the native mixin on the logical server.
pub(crate) fn on_click(
    host: &mut dyn ServerHost,
    entity_id: i32,
    kind: &str,
    result: &mut Option<InteractionResult>,
) {
    if kind != "minecraft:villager" || entity_id < 0 || result.is_some() {
        return;
    }
    let Some(player) = host.players().acting_player() else { return; };
    if player.is_secondary_use_active(host) != Some(true) {
        return;
    }
    let Some(entity) = host.entity(entity_id as u32) else { return; };
    let Some(merchant) = host.merchant(entity) else { return; };
    let Some(profession) = merchant.profession(host) else { return; };
    let Some(line) = line_for(&profession) else { return; };
    match talk(host, player, line) {
        Ok(true) => *result = Some(InteractionResult::SuccessServer),
        Ok(false) => {}
        Err(error) => {
            say(host, player, &format!("Ошибка заданий: {error:?}"));
            *result = Some(InteractionResult::Fail);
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
