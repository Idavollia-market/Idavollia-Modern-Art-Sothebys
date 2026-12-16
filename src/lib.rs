//! 《决战苏富比》规则入口。接收引擎的确定性随机源并为每次调用独立还原权威账本。

#![cfg_attr(not(test), no_std)]

extern crate alloc;
#[cfg(not(test))]
extern crate std;

mod actions;
mod cards;
mod presentation;
mod state;
#[cfg(test)]
mod tests;
mod view;

use alloc::{collections::BTreeSet, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde_json::{Value, json};
use state::{Board, Stage, public_event};

/// 五色收藏品拍卖插件。
#[derive(Default)]
pub struct Sothebys;

impl AtpPlugin for Sothebys {
    fn init_game(
        &self,
        mut input: InitGameInput,
        _: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_unstable_by_key(|p| p.seat_no);
        let ids: BTreeSet<_> = input.players.iter().map(|p| &p.id).collect();
        if !(3..=10).contains(&input.players.len())
            || ids.len() != input.players.len()
            || input.players.iter().any(|p| {
                p.seat_no == 0
                    || p.id.trim().is_empty()
                    || p.display_name.trim().is_empty()
                    || p.player_type == PlayerType::Npc
            })
            || input
                .players
                .windows(2)
                .any(|p| p[0].seat_no == p[1].seat_no)
        {
            return Err(AbiError::new(
                "invalid_players",
                "需要 3 至 10 个有效的真人或 AI 席位，标识与座号须各不相同",
            ));
        }
        let seats: Vec<_> = input
            .players
            .into_iter()
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();
        let identities = seats
            .iter()
            .map(|s| {
                (
                    s.actor_id.clone(),
                    PlayerIdentity {
                        role_id: Some("collector".into()),
                        team_id: None,
                    },
                )
            })
            .collect();
        let board = Board::new(input.room_id, seats);
        let events = alloc::vec![public_event(
            "auction_house_opened",
            None,
            json!({"seats":board.seats.len()})
        )];
        Ok(InitGameOutput {
            state: PluginState {
                data: board.encode()?,
                phase: board.phase(),
                identities,
            },
            events,
        })
    }

    fn validate_action(&self, input: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        let board = Board::decode(input.state)?;
        Ok(match board.decide(&input.actor_id, &input.action) {
            Ok(_) => ValidationResult::Valid,
            Err(message) => ValidationResult::Invalid {
                code: "invalid_auction_action".into(),
                message: message.into(),
                hint: None,
            },
        })
    }

    fn apply_action(
        &self,
        input: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = input.state;
        let mut board = Board::decode(state.data)?;
        let (i, decision) = board
            .decide(&input.actor_id, &input.action)
            .map_err(|m| AbiError::new("invalid_auction_action", m))?;
        let old_price = board.price;
        let mut events = Vec::new();
        board.apply(i, decision, rng, &mut events);
        let phase = board.phase();
        // 自由竞价加价后，上一个价格下停叫的席位重新获得行动机会，旧价操作同时失效。
        let reenter_phase = phase.name == state.phase.name
            && phase.round_num == state.phase.round_num
            && (phase.active_speaker_id != state.phase.active_speaker_id
                || (board.stage == Stage::Open && board.price != old_price));
        state.data = board.encode()?;
        state.phase = phase;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }

    fn check_victory(&self, input: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(Board::decode(input.state)?.victory())
    }

    fn get_fallback_action(
        &self,
        input: FallbackActionInput,
    ) -> Result<Option<GameAction>, AbiError> {
        Ok(Board::decode(input.state.data)?.fallback(&input.actor_id))
    }

    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(Board::decode(input.state.data)?.project(input.viewer))
    }

    fn extract_agent_context(&self, input: ExtractAgentContextInput) -> Result<Value, AbiError> {
        Ok(Board::decode(input.state.data)?.context(&input.viewer))
    }

    fn project_presentation(
        &self,
        input: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        Ok(presentation::project(&input.viewer, &input.step_events))
    }
}

export_plugin!(Sothebys);
