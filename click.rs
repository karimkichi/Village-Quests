fn before_click(
    game: &mut crate::game::Game<'_>,
    main_hand: bool,
    entity: i32,
    kind: &str,
    result: &mut Option<mod_api::InteractionResult>,
) {
    if main_hand && game.is_logical_server() {
        village_quests_runtime::on_click(game, entity, kind, result);
    }
}
