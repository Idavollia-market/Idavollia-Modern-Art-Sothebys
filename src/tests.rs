//! 牌表、拍卖交割、市场估价以及席位和演出隔离的回归测试。

use crate::{
    Sothebys,
    cards::{CATALOG, Card, deck},
    presentation,
    state::{Board, Mode, Stage},
};
use alloc::{collections::BTreeSet, format, string::String, vec, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*};
use serde_json::{Value, json};

struct Seed(u64, usize);

impl PluginRng for Seed {
    fn next_u64(&mut self) -> u64 {
        self.1 += 1;
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }
}

fn seats(n: usize) -> Vec<PlayerSeatView> {
    (0..n)
        .map(|i| PlayerSeatView {
            actor_id: format!("p{i}"),
            seat_no: i as u32 + 1,
            display_name: format!("藏家{}", i + 1),
        })
        .collect()
}

fn card(source: u16) -> Card {
    Card(CATALOG.iter().position(|a| a.source == source).unwrap() as u16)
}

fn action(kind: &str, payload: Value) -> GameAction {
    GameAction {
        action_type: kind.into(),
        payload,
        client_req_id: None,
        expected_phase_seq: None,
    }
}

fn viewer(id: &str, access: ViewerAccess) -> ViewerContext {
    ViewerContext {
        viewer_id: id.into(),
        access,
        role_id: None,
        team_id: None,
    }
}

fn fixture(n: usize) -> Board {
    let mut board = Board::new("auction-test".into(), seats(n));
    board.stage = Stage::Consign;
    board.deck = deck(true);
    for (i, hand) in board.hands.iter_mut().enumerate() {
        hand.push(Card(55 + i as u16));
    }
    board
}

fn step(b: &mut Board, i: usize, kind: &str, payload: Value) -> Vec<NewEvent> {
    let id = b.seats[i].actor_id.clone();
    let (actor, decision) = b.decide(&id, &action(kind, payload)).expect("这一步应合法");
    let mut events = vec![];
    b.apply(actor, decision, &mut events);
    events
}

fn list(b: &mut Board, source: u16) -> Vec<NewEvent> {
    let i = b.turn;
    let c = card(source);
    b.hands[i].push(c);
    step(b, i, "consign", json!({"card_id":c.key()}))
}

fn invalid(b: &Board, i: usize, kind: &str, payload: Value) {
    assert!(
        b.decide(&b.seats[i].actor_id, &action(kind, payload))
            .is_err()
    );
}

#[test]
fn printed_catalog_and_saved_deck_match_source() {
    let printed = deck(true);
    let saved = deck(false);
    assert_eq!((printed.len(), saved.len()), (84, 170));
    for cards in [&printed, &saved] {
        assert_eq!(
            cards.iter().map(|c| c.key()).collect::<BTreeSet<_>>().len(),
            cards.len()
        );
    }
    let counts = |cards: &[Card]| {
        let mut n = [0; 5];
        for c in cards {
            n[c.art().family as usize] += 1;
        }
        n
    };
    assert_eq!(counts(&printed), [15, 16, 17, 18, 18]);
    assert_eq!(counts(&saved), [31, 32, 35, 36, 36]);
    let keys = saved.iter().map(|card| card.key()).collect::<Vec<_>>();
    assert!(
        keys.iter()
            .all(|a| keys.iter().all(|b| a == b || !b.contains(a)))
    );
    assert_eq!(printed.iter().filter(|c| c.art().stolen).count(), 10);
    assert!(printed.iter().all(|c| (1..=5).contains(&c.art().crowns)));
    assert_eq!(saved.iter().filter(|c| c.art().source == 4702).count(), 3);
    assert_eq!(saved.iter().filter(|c| c.art().source == 4700).count(), 1);
}

#[test]
fn validates_seats_after_filtering_gm() {
    let players = seats(3)
        .into_iter()
        .rev()
        .map(|s| RoomPlayer {
            id: s.actor_id,
            seat_no: s.seat_no,
            display_name: s.display_name,
            player_type: PlayerType::Ai,
        })
        .collect::<Vec<_>>();
    let init = |p: Vec<RoomPlayer>| {
        Sothebys.init_game(
            InitGameInput {
                room_id: "r".into(),
                config: json!({}),
                players: p,
                rng_seed: 10,
            },
            &mut Seed(10, 0),
        )
    };
    let mut with_gm = players.clone();
    with_gm.push(RoomPlayer {
        id: "gm".into(),
        seat_no: 0,
        display_name: String::new(),
        player_type: PlayerType::Gm,
    });
    let out = init(with_gm).unwrap();
    let board = Board::decode(out.state.data).unwrap();
    assert_eq!(board.seats, seats(3));
    assert_eq!(out.state.identities.len(), 3);
    let mut bad = players.clone();
    bad[0].seat_no = bad[1].seat_no;
    assert!(init(bad).is_err());
    let mut bad = players.clone();
    bad[0].id = bad[1].id.clone();
    assert!(init(bad).is_err());
    let mut bad = players.clone();
    bad[0].display_name = " ".into();
    assert!(init(bad).is_err());
    let mut bad = players.clone();
    bad[0].seat_no = 0;
    assert!(init(bad).is_err());
    let mut bad = players.clone();
    bad[0].player_type = PlayerType::Npc;
    assert!(init(bad).is_err());
    assert!(init(players[..2].to_vec()).is_err());
}

#[test]
fn reproducible_shuffle_and_four_rounds_for_every_supported_mode() {
    for n in 3..=10 {
        for mode in Mode::options(n) {
            for seed in [1, 17, 41] {
                let mut b = Board::new("r".into(), seats(n));
                let mut repeat = b.clone();
                let mut rng = Seed(seed, 0);
                let mut again = Seed(seed, 0);
                b.start(mode, &mut rng, &mut vec![]);
                repeat.start(mode, &mut again, &mut vec![]);
                assert_eq!(
                    (b.encode().unwrap(), rng.1),
                    (repeat.encode().unwrap(), again.1)
                );
                let expected = match mode {
                    Mode::Book if n == 8 => 6,
                    Mode::Gala => [20, 17, 15, 14][n - 7],
                    _ => [11, 10, 10, 8, 8, 8][n - 3],
                };
                assert!(b.hands.iter().all(|h| h.len() == expected));
                assert_eq!(
                    b.deck.len() + n * expected,
                    if mode == Mode::Book { 84 } else { 170 }
                );
                let mut steps = 0;
                while b.victory().is_none() {
                    let (i, a) = (0..n)
                        .find_map(|i| b.fallback(&b.seats[i].actor_id).map(|a| (i, a)))
                        .expect("回合必须能推进");
                    step(&mut b, i, &a.action_type, a.payload);
                    steps += 1;
                    assert!(steps < 1300, "种子 {seed} 人数 {n} 玩法 {mode:?}");
                }
                assert_eq!(b.round, 4);
                assert_eq!(b.awards.len(), 4);
                assert!(b.seats.iter().all(|s| b.fallback(&s.actor_id).is_none()));
            }
        }
    }
}

#[test]
fn open_bidding_reopens_after_raise_and_consignor_may_buy() {
    let mut b = fixture(3);
    list(&mut b, 4700);
    assert_eq!(b.phase().floor_mode, FloorMode::OpenFloor);
    step(&mut b, 1, "pass", json!({}));
    step(&mut b, 2, "raise", json!({"amount":12}));
    invalid(&b, 2, "raise", json!({"amount":13}));
    invalid(&b, 1, "raise", json!({"amount":12}));
    invalid(&b, 1, "raise", json!({"amount":151}));
    invalid(&b, 1, "raise", json!({"amount":20.5}));
    step(&mut b, 1, "raise", json!({"amount":13}));
    step(&mut b, 0, "raise", json!({"amount":15}));
    step(&mut b, 1, "pass", json!({}));
    step(&mut b, 2, "pass", json!({}));
    assert_eq!(b.cash, [135, 150, 150]);
    assert_eq!(b.gallery[0], [card(4700)]);
    assert_eq!((b.stage, b.turn), (Stage::Consign, 1));
}

#[test]
fn once_around_has_one_chance_and_seller_speaks_last() {
    let mut b = fixture(3);
    list(&mut b, 4702);
    invalid(&b, 0, "raise", json!({"amount":11}));
    step(&mut b, 1, "raise", json!({"amount":11}));
    step(&mut b, 2, "pass", json!({}));
    assert_eq!(b.turn, 0);
    invalid(&b, 1, "raise", json!({"amount":13}));
    step(&mut b, 0, "pass", json!({}));
    assert_eq!(b.cash, [161, 139, 150]);
    assert_eq!(b.gallery[1], [card(4702)]);
}

#[test]
fn fixed_price_requires_affordability_and_forces_unsold_self_purchase() {
    let mut b = fixture(3);
    list(&mut b, 4705);
    invalid(&b, 0, "set_price", json!({"amount":151}));
    invalid(&b, 0, "set_price", json!({"amount":-1}));
    invalid(&b, 0, "set_price", json!({"amount":14,"x":0}));
    step(&mut b, 0, "set_price", json!({"amount":17}));
    b.cash[1] = 16;
    invalid(&b, 1, "buy", json!({}));
    step(&mut b, 1, "pass", json!({}));
    step(&mut b, 2, "pass", json!({}));
    assert_eq!(b.cash, [133, 16, 150]);
    assert_eq!(b.gallery[0], [card(4705)]);
}

#[test]
fn joint_consignors_split_odd_proceeds_and_rotate_from_partner() {
    for (buyer, expected) in [
        (0, [145, 150, 153, 150]),
        (1, [152, 145, 153, 150]),
        (2, [152, 150, 145, 150]),
    ] {
        let mut b = fixture(4);
        list(&mut b, 4701);
        for id in [4702, 4711, 4709, 4715] {
            b.hands[0].push(card(id));
        }
        for bad in [4711, 4709, 4715] {
            invalid(&b, 0, "pair", json!({"card_id":card(bad).key()}));
        }
        step(&mut b, 0, "pass", json!({}));
        step(&mut b, 1, "pass", json!({}));
        b.hands[2].push(card(4705));
        step(&mut b, 2, "pair", json!({"card_id":card(4705).key()}));
        assert_eq!(b.counts, [0, 0, 0, 2, 0]);
        step(&mut b, 2, "set_price", json!({"amount":5}));
        while b.stage == Stage::Buy {
            let i = b.turn;
            step(
                &mut b,
                i,
                if i == buyer { "buy" } else { "pass" },
                json!({}),
            );
        }
        assert_eq!(b.cash, expected);
        assert!(b.last.contains("收 2 万") && b.last.contains("收 3 万"));
        assert_eq!(b.last.contains("银行"), buyer != 1);
        assert_eq!(b.gallery[buyer], [card(4701), card(4705)]);
        assert_eq!(b.turn, 3);
    }
    let mut b = fixture(3);
    list(&mut b, 4701);
    for i in 0..3 {
        step(&mut b, i, "pass", json!({}));
    }
    assert_eq!(b.gallery[0], [card(4701)]);
    assert_eq!(b.cash, [150; 3]);
}

#[test]
fn sealed_bids_reveal_together_and_resolve_by_seat_not_arrival_order() {
    for (mode, winner, balances) in [
        (Mode::Table, 1, [143, 143, 148]),
        (Mode::Book, 0, [143, 150, 150]),
    ] {
        let mut b = fixture(3);
        b.mode = mode;
        list(&mut b, 4721);
        assert_eq!(b.phase().floor_mode, FloorMode::Concurrent);
        let before = b.project(viewer("audience", ViewerAccess::Spectator));
        let waiting = b.project(viewer("p1", ViewerAccess::Player));
        assert!(waiting.private_state.get("sealed_bid").is_none());
        assert_eq!(waiting.public_state["gallery"][1]["hand_count"], b.hands[1].len());
        let private = step(&mut b, 2, "seal", json!({"amount":2}));
        assert_eq!(waiting, b.project(viewer("p1", ViewerAccess::Player)));
        assert!(
            private
                .iter()
                .all(|e| matches!(e.visibility, VisibilityScope::Players { .. }))
        );
        assert_eq!(
            before,
            b.project(viewer("audience", ViewerAccess::Spectator))
        );
        assert_eq!(
            b.project(viewer("p2", ViewerAccess::Player)).private_state["sealed_bid"],
            2
        );
        assert_eq!(
            b.project(viewer("p1", ViewerAccess::Player)).private_state["sealed_bid"],
            Value::Null
        );
        invalid(&b, 2, "seal", json!({"amount":9}));
        step(&mut b, 1, "seal", json!({"amount":7}));
        let revealed = step(&mut b, 0, "seal", json!({"amount":7}));
        assert_eq!(b.gallery[winner], [card(4721)]);
        assert_eq!(b.cash, balances);
        assert_eq!(
            revealed
                .iter()
                .find(|e| e.event_type == "bids_revealed")
                .unwrap()
                .payload["bids"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }
    let mut b = fixture(3);
    list(&mut b, 4721);
    for i in [2, 1, 0] {
        step(&mut b, i, "seal", json!({"amount":0}));
    }
    assert_eq!(b.gallery[0], [card(4721)]);
    assert_eq!(b.cash, [150; 3]);
}

#[test]
fn stolen_art_lowest_bid_takes_card_and_others_pay_bank() {
    let mut b = fixture(4);
    list(&mut b, 4709);
    invalid(&b, 0, "seal", json!({"amount":3}));
    invalid(&b, 1, "seal", json!({"amount":0}));
    step(&mut b, 2, "seal", json!({"amount":3}));
    step(&mut b, 1, "seal", json!({"amount":3}));
    step(&mut b, 3, "seal", json!({"amount":8}));
    assert_eq!(b.gallery[1], [card(4709)]);
    assert_eq!(b.cash, [150, 150, 147, 142]);
    let mut b = fixture(3);
    b.cash[2] = 0;
    list(&mut b, 4709);
    step(&mut b, 1, "seal", json!({"amount":1}));
    step(&mut b, 2, "seal", json!({"amount":0}));
    assert_eq!(b.gallery[2], [card(4709)]);
}

#[test]
fn sixth_piece_closes_before_sale_and_both_joint_cards_are_discarded() {
    let mut b = fixture(3);
    b.counts[3] = 4;
    list(&mut b, 4701);
    step(&mut b, 0, "pass", json!({}));
    b.hands[1].push(card(4700));
    let events = step(&mut b, 1, "pair", json!({"card_id":card(4700).key()}));
    assert!(events.iter().all(|e| e.event_type != "sale"));
    assert_eq!(b.counts[3], 6);
    assert_eq!(b.stage, Stage::RoundEnd);
    assert_eq!(b.turn, 2);
    assert!(b.gallery.iter().all(Vec::is_empty));
    assert_eq!(b.cash, [150; 3]);
    step(&mut b, 2, "next_round", json!({}));
    assert_eq!((b.stage, b.turn, b.round), (Stage::Consign, 2, 2));
    assert!(b.lot.is_empty());
}

#[test]
fn market_rewards_presence_priority_history_and_crowns_and_caps_fines() {
    let mut b = fixture(3);
    b.round = 3;
    b.awards = vec![[30, 0, 0, 20, 10], [0, 0, 30, 20, 10]];
    b.counts = [5, 5, 0, 6, 3];
    b.gallery[0] = vec![card(4705), card(4715)];
    b.gallery[1] = vec![card(4713)];
    b.gallery[2] = vec![card(4732), card(4800)];
    b.close_round(1, &mut vec![]);
    assert_eq!(b.awards[2], [20, 10, 0, 30, 0]);
    assert_eq!(b.total_prices(), [50, 10, 30, 70, 20]);
    assert_eq!(b.cash, [430, 0, 330]);
    let seat = b.project(viewer("p1", ViewerAccess::Player));
    assert_eq!(seat.private_state["before_close"], 150);
    assert_eq!(seat.private_state["cash"], 0);
    assert!(seat.public_state.get("final_cash").is_none());
    let guest = b.project(viewer("viewer", ViewerAccess::Spectator));
    assert!(!json!(guest).to_string().contains("before_close"));
    b.round = 4;
    b.gallery = vec![vec![], vec![], vec![]];
    b.cash = vec![250, 100, 250];
    b.counts = [0; 5];
    b.close_round(0, &mut vec![]);
    assert_eq!(b.awards[3], [0; 5]);
    assert_eq!(b.victory().unwrap().winner_ids, ["p0", "p2"]);
    let guest = b.project(viewer("viewer", ViewerAccess::Spectator));
    assert_eq!(guest.public_state["final_cash"], json!([250,100,250]));
}

#[test]
fn last_card_closes_round_without_an_auction_and_empty_hands_skip_selling() {
    let mut b = fixture(3);
    b.hands.iter_mut().for_each(Vec::clear);
    list(&mut b, 4705);
    assert_eq!(b.stage, Stage::RoundEnd);
    assert_eq!(b.counts[3], 1);
    assert!(b.gallery.iter().all(Vec::is_empty));
    let mut b = fixture(3);
    b.hands[1].clear();
    list(&mut b, 4705);
    step(&mut b, 0, "set_price", json!({"amount":3}));
    step(&mut b, 1, "buy", json!({}));
    assert_eq!(b.gallery[1], [card(4705)]);
    assert_eq!(b.turn, 2);
}

fn stage_components(view: &ProjectedView) -> Vec<&StageComponent> {
    fn walk<'a>(node: &'a LayoutNode, out: &mut Vec<&'a StageComponent>) {
        match node {
            LayoutNode::Item { content, props } => {
                if matches!(content, StageComponent::NamedSandboxPanel { .. }) {
                    assert_eq!(props.height, Some(LayoutSize::Auto));
                }
                out.push(content);
            }
            LayoutNode::Row { children, .. } | LayoutNode::Column { children, .. } => {
                for child in children {
                    walk(child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    for dir in &view.ui_directives {
        if let UiDirective::Layout { root } = dir {
            walk(root, &mut out);
        }
    }
    out
}

#[test]
fn panels_follow_public_lots_and_keep_seat_actions_available_without_a_bundle() {
    let mut board = fixture(3);
    let check = |b: &Board, auction_open: bool| {
        for camera in [
            viewer("p0", ViewerAccess::Player),
            viewer("p1", ViewerAccess::Player),
            viewer("spectator", ViewerAccess::Spectator),
            viewer("replay", ViewerAccess::AuthorizedReplay),
        ] {
            let view = b.project(camera);
            assert!(matches!(view.ui_directives.first(), Some(UiDirective::Layout { .. })));
            assert!(view.ui_directives[1..].iter().all(|d| matches!(d, UiDirective::SecretDrawer { .. })));
            let serialized = serde_json::to_value(&view.ui_directives[0]).unwrap();
            assert_eq!(serialized["component"], "layout");
            assert!(!serialized.to_string().contains("center_note"));
            let leaves = stage_components(&view);
            assert!(matches!(leaves.first(), Some(StageComponent::TableScene { .. })));
            let panels: Vec<&str> = leaves
                .iter()
                .filter_map(|c| match c {
                    StageComponent::NamedSandboxPanel { panel_id } => Some(panel_id.as_str()),
                    _ => None,
                })
                .collect();
            if auction_open {
                assert_eq!(panels, ["auction", "market"]);
            } else {
                assert_eq!(panels, ["market"]);
            }
        }
    };

    check(&board, false);
    list(&mut board, 4705);
    check(&board, true);
    step(&mut board, 0, "set_price", json!({"amount": 5}));
    check(&board, true);
    step(&mut board, 1, "buy", json!({}));
    check(&board, false);
    board.counts[card(4705).art().family as usize] = 5;
    list(&mut board, 4705);
    assert!(matches!(board.stage, Stage::RoundEnd));
    assert!(!board.lot.is_empty());
    check(&board, false);
}

#[test]
fn table_picks_and_motion_obey_private_hand_ownership() {
    let mut b = Board::new("auction-test".into(), seats(7));
    b.start(Mode::Gala, &mut Seed(17, 0), &mut vec![]);
    let seller = b.turn;
    let piece = *b.hands[seller].last().unwrap();
    let owner = viewer(&b.seats[seller].actor_id, ViewerAccess::Player);
    let audience = viewer("spectator", ViewerAccess::Spectator);
    let other = viewer(&b.seats[b.next(seller)].actor_id, ViewerAccess::Player);
    let before = b.project(owner.clone());
    let consign_offer = before
        .allowed_actions
        .iter()
        .find(|a| a.action_type == "consign")
        .unwrap();
    let consign_options = consign_offer.payload_schema["properties"]["card_id"]["oneOf"]
        .as_array()
        .unwrap();
    assert_eq!(consign_options.len(), 20);
    assert!(
        consign_options
            .iter()
            .any(|o| o["const"] == piece.key() && o["title"].as_str().is_some_and(|t| !t.is_empty()))
    );
    let (scene, actions) = stage_components(&before)
        .into_iter()
        .find_map(|component| {
            if let StageComponent::TableScene { zones, actions, .. } = component {
                Some((zones, actions))
            } else {
                None
            }
        })
        .unwrap();
    let hand = scene.iter().find(|z| z.id == "hand").unwrap();
    assert!(matches!(hand.slot, TableSlot::Choices));
    assert_eq!(hand.cards.len(), 20);
    assert!(actions.iter().any(|a| a.action_type == "consign" &&
        a.bindings.contains(&TableBinding::cards("hand", "card_id"))));
    assert!(hand.cards.iter().any(|tile| tile.instance_id.as_deref() == Some(&piece.key())));
    let offer = before.allowed_actions.iter().find(|a| a.action_type == "consign").unwrap();
    assert!(hand.cards.iter().all(|tile| offer.payload_schema.to_string().contains(tile.instance_id.as_deref().unwrap())));
    for v in [&audience, &other] {
        let projected = b.project(v.clone());
        let json = serde_json::to_value(&projected).unwrap();
        assert!(!json.to_string().contains(&format!("\"{}\"", piece.key())));
        assert!(projected.allowed_actions.is_empty());
    }
    let other_view = b.project(other.clone());
    assert_eq!(other_view.private_state["cash"], 150);
    assert_eq!(other_view.private_state["hand"].as_array().unwrap().len(), 20);
    let spectators = b.project(audience.clone());
    assert_eq!(spectators.private_state, json!({}));
    assert!(spectators.allowed_actions.is_empty());
    assert!(
        !spectators
            .ui_directives
            .iter()
            .any(|d| matches!(d, UiDirective::SecretDrawer { .. }))
    );
    for a in [
        ViewerAccess::GameMaster,
        ViewerAccess::AuthorizedSpectator,
        ViewerAccess::AuthorizedReplay,
    ] {
        let readonly = b.project(viewer("official", a));
        assert!(readonly.allowed_actions.is_empty());
        assert_eq!(
            readonly.private_state["accounts"].as_array().unwrap().len(),
            b.seats.len()
        );
    }
    let events = step(&mut b, seller, "consign", json!({"card_id":piece.key()}));
    let all = events
        .into_iter()
        .enumerate()
        .map(|(i, e)| GameEvent {
            seq: i as u64 + 1,
            event_type: e.event_type,
            actor_id: e.actor_id,
            payload: e.payload,
            visibility: e.visibility,
            created_at_ms: 0,
        })
        .collect::<Vec<_>>();
    let public = all
        .iter()
        .filter(|e| e.visibility == VisibilityScope::Public)
        .cloned()
        .collect::<Vec<_>>();
    let mine = presentation::project(&owner, &all).unwrap();
    assert_eq!(mine.cues[0].from, Some(BoardAnchor::instance(piece.key())));
    for v in [other, audience] {
        let projected = presentation::project(&v, &public).unwrap();
        assert_eq!(
            projected.cues[0].from,
            Some(BoardAnchor::seat(&owner.viewer_id))
        );
        assert_eq!(projected.cues[0].to, Some(BoardAnchor::instance("lot:0")));
        assert_eq!(projected.cues[0].face, Some(CardFace::Up));
        assert!(
            !serde_json::to_string(&projected)
                .unwrap()
                .contains("hand-card-")
        );
    }
}

#[test]
fn room_settings_start_play_and_reject_unsupported_options() {
    let open = |n: u32, config: Value| Sothebys.init_game(InitGameInput {
        room_id: "room".into(), config, rng_seed: 18,
        players: (1..=n).map(|seat_no| RoomPlayer {
            id: format!("p{seat_no}"), seat_no, display_name: format!("玩家{seat_no}"), player_type: PlayerType::Ai,
        }).collect(),
    }, &mut Seed(18,0));
    for config in ["table","book","gala"].map(|mode| json!({"mode":mode})) {
        let out = open(7, config.clone()).unwrap();
        let board = Board::decode(out.state.data).unwrap();
        assert_eq!(board.mode.id(), config["mode"]);
        assert_eq!(board.stage, Stage::Consign);
        assert!(board.hands.iter().all(|hand| !hand.is_empty()));
    }
    for (n, config) in [(6, json!({"mode":"gala"})), (9, json!({"mode":"table"})), (10, json!({"mode":"book"}))] {
        assert!(open(n, config).is_err());
    }
}
