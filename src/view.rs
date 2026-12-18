//! 拍卖厅视角。拍品、行情、收藏与落槌价公开，现金、手牌和未揭暗标按查看席位裁剪。

use crate::{
    actions::Choice,
    cards::{Card, FAMILIES},
    state::{Board, Mode, Stage},
};
use alloc::{format, string::String, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

fn pick(action: &str, field: &str, value: Value) -> TablePick {
    TablePick {
        action_type: action.into(),
        field: field.into(),
        value,
        requires: vec![],
        target_ids: vec![],
        primary: true,
        await_drop: None,
        hint: None,
        confirm: Some(true),
    }
}

fn tile(asset: String, alt: String, detail: Option<String>) -> TableCard {
    TableCard {
        instance_id: None,
        asset_id: asset,
        alt: alt.clone(),
        caption: Some(alt),
        detail,
        detail_placement: None,
        face_down: false,
        pick: None,
    }
}

fn artwork(card: Card, anchor: String) -> TableCard {
    let art = card.art();
    let mut tile = tile(
        art.asset(),
        art.name.into(),
        Some(format!(
            "{} · {}冠 · {}{}",
            art.family.name(),
            art.crowns,
            art.method.label(),
            if art.stolen {
                " · 失窃品，入榜要交罚款"
            } else {
                ""
            }
        )),
    );
    tile.instance_id = Some(anchor);
    tile
}

fn zone(id: &str, label: &str, slot: TableSlot, cards: Vec<TableCard>) -> TableZone {
    TableZone {
        id: id.into(),
        label: label.into(),
        slot,
        cards,
        count: None,
        when_field: None,
        order_field: None,
        drops: None,
        tokens: None,
    }
}

fn mode_detail(mode: Mode) -> &'static str {
    match mode {
        Mode::Table => "存档的 170 张牌。分三次发牌，普通暗标亮出的钱全部交银行。",
        Mode::Book => "84 种藏品各一张。按手册人数表发牌，普通暗标只有得主付款。",
        Mode::Gala => "使用存档扩充牌堆。7 至 10 人开局一次发齐，沿用存档暗标付款规则。",
    }
}

impl Board {
    fn player_viewer(&self, viewer: &ViewerContext) -> Option<usize> {
        (viewer.access == ViewerAccess::Player)
            .then(|| self.seat(&viewer.viewer_id))
            .flatten()
    }

    fn privileged(viewer: &ViewerContext) -> bool {
        matches!(
            viewer.access,
            ViewerAccess::GameMaster
                | ViewerAccess::AuthorizedReplay
                | ViewerAccess::AuthorizedSpectator
        )
    }

    fn private_seat(&self, i: usize) -> Value {
        let hand=self.hands[i].iter().map(|card|{
            let art=card.art();
            json!({"card_id":card.key(),"family":art.family as u8,"method":art.method as u8,"crowns":art.crowns,"stolen":art.stolen})
        }).collect::<Vec<_>>();
        let mut data = json!({"cash":self.cash[i],"hand":hand,"sealed_bid":(self.stage==Stage::Sealed).then_some(self.responses[i]).flatten()});
        data.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null()
                && !(matches!(key.as_str(), "hand") && value.as_array().is_some_and(|a| a.is_empty()))
        });
        data
    }

    fn private_view(&self, viewer: &ViewerContext) -> Value {
        if let Some(i) = self.player_viewer(viewer) {
            return self.private_seat(i);
        }
        if Self::privileged(viewer) {
            // 授权总览按印刷图号列牌。逐牌复制造型、拍法与操作字段会浪费十人局的沙盒预算。
            let accounts=self.seats.iter().enumerate().map(|(i,seat)|json!({
                "actor_id":seat.actor_id, "cash":self.cash[i],
                "hand":self.hands[i].iter().map(|c|c.art().source).collect::<Vec<_>>(),
                "sealed_bid":(self.stage==Stage::Sealed).then_some(self.responses[i]).flatten()
            })).collect::<Vec<_>>();
            return json!({"accounts":accounts});
        }
        json!({})
    }

    fn summary(&self) -> String {
        let turn = &self.seats[self.turn].display_name;
        let instruction = match self.stage {
            Stage::Setup => {
                return format!("{turn} 选择开局规则。每人 150 万本金，四轮后按现金排名。");
            }
            Stage::Finished => return self.victory().expect("终局已有结算").summary,
            Stage::RoundEnd => return format!("{} {turn} 开启下一轮。", self.last),
            Stage::Consign => format!("{turn} 选择一件手牌送拍。"),
            Stage::Pair => format!("{turn} 可以加入同色、非黑边的普通拍品，或放弃搭拍。"),
            Stage::Open | Stage::Once => {
                let bid = self.leader.map_or_else(
                    || "尚未有人出价".into(),
                    |i| format!("{} 领价 {} 万", self.seats[i].display_name, self.price),
                );
                if self.stage == Stage::Once {
                    format!("优先承购，轮到{turn}。{bid}。")
                } else {
                    format!("自由竞价，{bid}。其他人可以加价或停叫。")
                }
            }
            Stage::Price => format!("{turn} 为拍品开一口价，无人接受时须按原价自购。"),
            Stage::Buy => format!("一口价 {} 万，轮到{turn}决定是否买下。", self.price),
            Stage::Sealed if self.stolen_lot() => {
                "黑边暗标：主持人以外的每一席密封出价，最低者拿牌并收回出价，其余人付款。".into()
            }
            Stage::Sealed => "所有人密封出价，齐标后同时公开。".into(),
        };
        instruction
    }

    fn public_view(&self) -> Value {
        let gallery=self.gallery.iter().enumerate().map(|(i,cards)| {
            // 印刷图号描述公开牌面，皇冠净数供模型估价；同色失窃品的皇冠抵减净值。
            let mut net_crowns=[0i32;5];
            for card in cards {
                let art=card.art();
                let value=i32::from(art.crowns);
                net_crowns[art.family as usize]+=if art.stolen {-value} else {value};
            }
            json!({"actor_id":self.seats[i].actor_id,"hand_count":self.hands[i].len(),"artworks":cards.iter().map(|c|c.art().source).collect::<Vec<_>>(),"net_crowns":net_crowns})
        }).collect::<Vec<_>>();
        let mut data = json!({"summary":self.summary(),"mode":self.mode.id(),"counts":self.counts,"awards":self.awards,
            "family_order":FAMILIES.map(|f|f.name()),"cumulative_prices":self.total_prices(),
            "lot":self.lot.iter().map(|c|{let a=c.art(); json!({"artwork":a.source,"name":a.name,"family":a.family as u8,"method":a.method as u8,"crowns":a.crowns,"stolen":a.stolen})}).collect::<Vec<_>>(),"seller":self.seats[self.seller].actor_id,
            "original_seller":self.seats[self.original].actor_id,"gallery":gallery,"deck_remaining":self.deck.len(),
            "high_bidder":self.leader.map(|i|&self.seats[i].actor_id),"price":self.price,
            "final_cash":(self.stage==Stage::Finished).then_some(&self.cash),"victory":self.victory()});
        data.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null()
                && !(matches!(key.as_str(), "lot") && value.as_array().is_some_and(|a| a.is_empty()))
        });
        data
    }

    fn market_zone(&self) -> TableZone {
        let total = self.total_prices();
        let rows = FAMILIES
            .iter()
            .enumerate()
            .map(|(i, family)| {
                let history = self
                    .awards
                    .iter()
                    .map(|r| format!("+{}", r[i]))
                    .collect::<Vec<_>>()
                    .join(" / ");
                let detail = format!(
                    "本轮出现 {} 件；历轮价码 {}。本轮入榜才可按累计价兑现。",
                    self.counts[i],
                    if history.is_empty() {
                        "尚无价码"
                    } else {
                        &history
                    }
                );
                tile(
                    format!("family-{i}"),
                    format!(
                        "{} · {}件 · {}万/冠",
                        family.name(),
                        self.counts[i],
                        total[i]
                    ),
                    Some(detail),
                )
            })
            .collect();
        zone("market", "五类行情", TableSlot::Pile, rows)
    }

    fn table(&self, viewer: &ViewerContext, choices: &[Choice]) -> UiDirective {
        let mine = self.player_viewer(viewer);
        let seats = self
            .seats
            .iter()
            .enumerate()
            .map(|(i, seat)| {
                let status = if self.stage == Stage::Finished {
                    format!("终局 {} 万", self.cash[i])
                } else {
                    format!("藏品 {} 件", self.gallery[i].len())
                };
                let mut badges = vec![];
                if i == self.seller && !self.lot.is_empty() {
                    badges.push(TableBadge {
                        label: "主持".into(),
                        tone: BadgeTone::Accent,
                    });
                }
                if Some(i) == self.leader {
                    badges.push(TableBadge {
                        label: format!("领价 {} 万", self.price),
                        tone: BadgeTone::Success,
                    });
                }
                let cards = self.gallery[i]
                    .iter()
                    .enumerate()
                    .map(|(j, &c)| artwork(c, format!("gallery:{}:{j}", seat.actor_id)))
                    .collect();
                TableSeat {
                    actor_id: seat.actor_id.clone(),
                    status,
                    badges,
                    dimmed: false,
                    concealed: if mine == Some(i) {
                        0
                    } else {
                        self.hands[i].len() as u32
                    },
                    back_asset: Some("back".into()),
                    token_asset: None,
                    shown: cards,
                    tokens: None,
                }
            })
            .collect();
        let mut zones = vec![];
        if self.stage == Stage::Setup {
            let modes = Mode::options(self.seats.len())
                .iter()
                .map(|&m| {
                    let mut card = tile(
                        format!("mode-{}", m.id()),
                        m.label().into(),
                        Some(mode_detail(m).into()),
                    );
                    if !choices.is_empty() {
                        card.pick = Some(pick("choose_mode", "mode", json!(m.id())));
                    }
                    card
                })
                .collect();
            zones.push(zone("rules", "选择本场规则", TableSlot::Choices, modes));
        } else {
            let lot = self
                .lot
                .iter()
                .enumerate()
                .map(|(j, &c)| artwork(c, format!("lot:{j}")))
                .collect();
            let title = if matches!(self.stage, Stage::RoundEnd | Stage::Finished) {
                "封盘弃置"
            } else {
                "拍卖台"
            };
            let mut auction = zone("lot", title, TableSlot::Center, lot);
            let prices = self.total_prices();
            auction.tokens = Some(
                FAMILIES
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.counts[*i] > 0)
                    .map(|(i, f)| TableToken {
                        instance_id: None,
                        asset_id: self
                            .awards
                            .last()
                            .filter(|r| {
                                matches!(self.stage, Stage::RoundEnd | Stage::Finished) && r[i] > 0
                            })
                            .map_or_else(|| format!("family-{i}"), |r| format!("quote-{}", r[i])),
                        label: format!(
                            "{} · {} 件 · 累计 {} 万/冠",
                            f.name(),
                            self.counts[i],
                            prices[i]
                        ),
                        count: Some(u32::from(self.counts[i])),
                    })
                    .collect(),
            );
            zones.push(auction);
            let mut back = tile("back".into(), "剩余牌库".into(), None);
            back.face_down = true;
            let mut pile = zone(
                "deck",
                "牌库",
                TableSlot::Pile,
                if self.deck.is_empty() {
                    vec![]
                } else {
                    vec![back]
                },
            );
            pile.count = Some(self.deck.len() as u32);
            zones.push(pile);
            zones.push(self.market_zone());
            if let Some(i) = mine.filter(|&seat| !self.hands[seat].is_empty()) {
                let playable = choices.iter().find_map(|choice| match choice {
                    Choice::Consign(cards) | Choice::Pair(cards) => Some((choice.id(), cards)),
                    _ => None,
                });
                let cards = self.hands[i]
                    .iter()
                    .map(|&c| {
                        let id = c.key();
                        let mut tile = artwork(c, id.clone());
                        if let Some((verb, available)) = playable
                            && available.contains(&c)
                        {
                            tile.pick = Some(pick(verb, "card_id", json!(id)));
                        }
                        tile
                    })
                    .collect();
                // 大拍卖起手可有二十张。候选区允许换行，并保留私有牌号供点选与飞牌定位。
                let label = match playable {
                    Some(("consign", _)) => "点选一件藏品送拍",
                    Some(("pair", _)) => "点选同色藏品搭拍",
                    _ => "你的手牌",
                };
                zones.push(zone("hand", label, TableSlot::Choices, cards));
            }
        }
        UiDirective::TableScene {
            center_note: None,
            seats,
            zones,
        }
    }

    pub fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let mine = self.player_viewer(&viewer);
        let choices = mine.map(|i| self.choices(i)).unwrap_or_default();
        let mut ui = vec![self.table(&viewer, &choices)];
        // 封盘时桌心仍保留触发封盘的牌，但那件藏品已不可叫价。
        if !self.lot.is_empty() && !matches!(self.stage, Stage::RoundEnd | Stage::Finished) {
            ui.push(UiDirective::NamedSandboxPanel {
                panel_id: "auction".into(),
            });
        }
        let mut market_row = vec![UiDirective::NamedSandboxPanel {
            panel_id: "market".into(),
        }];
        if !choices.is_empty() {
            market_row.push(UiDirective::ActionBar);
        }
        ui.push(UiDirective::Row {
            children: market_row,
        });
        if let Some(i) = mine {
            let mut entries = vec![SecretEntry {
                label: "可用现金".into(),
                content: format!("{} 万", self.cash[i]),
                asset_id: None,
            }];
            if self.stage == Stage::Sealed
                && let Some(bid) = self.responses[i]
            {
                entries.push(SecretEntry {
                    label: "你已密封的报价".into(),
                    content: format!("{bid} 万"),
                    asset_id: None,
                });
            }
            ui.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: true,
            });
        } else if Self::privileged(&viewer) {
            let mut entries = Vec::new();
            for (i, seat) in self.seats.iter().enumerate() {
                entries.push(SecretEntry {
                    label: seat.display_name.clone(),
                    content: format!("现金 {} 万", self.cash[i]),
                    asset_id: None,
                });
                if self.stage == Stage::Sealed
                    && let Some(bid) = self.responses[i]
                {
                    entries.push(SecretEntry {
                        label: format!("{} · 暗标", seat.display_name),
                        content: format!("{bid} 万"),
                        asset_id: None,
                    });
                }
                if !self.hands[i].is_empty() {
                    let names = self.hands[i]
                        .iter()
                        .map(|c| c.art().name)
                        .collect::<Vec<_>>()
                        .join("、");
                    entries.push(SecretEntry {
                        label: format!("{} · 手牌", seat.display_name),
                        content: names,
                        asset_id: None,
                    });
                }
            }
            ui.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: false,
            });
        }
        let phase = self.phase();
        ProjectedView {
            room_id: self.room_id.clone(),
            viewer_id: viewer.viewer_id.clone(),
            phase: phase.name,
            phase_seq: 0,
            round_num: self.round,
            floor_mode: phase.floor_mode,
            active_speaker_id: phase.active_speaker_id,
            players: self.seats.clone(),
            public_state: self.public_view(),
            private_state: self.private_view(&viewer),
            allowed_actions: choices.iter().map(Choice::descriptor).collect(),
            ui_directives: ui,
        }
    }
}
