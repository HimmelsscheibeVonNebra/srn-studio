//! 웹(WASM) 바인딩. JS와는 JSON 문자열로만 주고받아 경계를 최소화한다.

use wasm_bindgen::prelude::*;

/// 전체 .srn 프로그램을 실행해 결과 JSON을 반환한다.
#[wasm_bindgen]
pub fn run_program(src: &str) -> String {
    serde_json::to_string(&srn_core::run_program(src)).unwrap_or_else(|e| {
        format!(r#"{{"ok":false,"nets":[],"runs":[],"error":"직렬화 실패: {e}"}}"#)
    })
}

/// 토큰 게임용: net 컴파일 결과에서 UI 렌더링 정보를 반환한다.
#[wasm_bindgen]
pub fn net_info(src: &str) -> String {
    match srn_core::program::compile_net(src) {
        Ok((net, rewards)) => {
            let (state_count, tangible_count) = match srn_core::reach::reachability(&net) {
                Ok(rg) => (rg.markings.len(), rg.tangible_orig.len()),
                Err(_) => (0, 0),
            };
            let info = NetInfoJson {
                places: net.places.iter().enumerate()
                    .map(|(i, p)| PlaceJson { name: p.name.clone(), tokens: net.init[i] })
                    .collect(),
                transitions: net.transitions.iter().map(|t| TransitionJson {
                    name: t.name.clone(),
                    kind: match t.kind {
                        srn_core::model::TKind::Timed => "timed",
                        srn_core::model::TKind::Immediate => "immediate",
                    },
                    rate: srn_core::model::Net::timed_rate(&net, t),
                    layout: Vec::new(),
                }).collect(),
                rewards: rewards.iter().map(|r| RewardJson { name: r.name.clone() }).collect(),
                state_count,
                tangible_count,
            };
            serde_json::to_string(&info).unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
        }
        Err(e) => format!(r#"{{"error":"{e}"}}"#),
    }
}

#[derive(serde::Serialize)]
struct NetInfoJson {
    places: Vec<PlaceJson>,
    transitions: Vec<TransitionJson>,
    rewards: Vec<RewardJson>,
    state_count: usize,
    tangible_count: usize,
}

#[derive(serde::Serialize)]
struct PlaceJson {
    name: String,
    tokens: u32,
}

#[derive(serde::Serialize)]
struct TransitionJson {
    name: String,
    kind: &'static str,
    rate: f64,
    #[allow(dead_code)]
    layout: Vec<f64>,
}

#[derive(serde::Serialize)]
struct RewardJson {
    name: String,
}

/// 토큰 게임: 현재 마킹에서 활성 전이·마킹 상태를 반환한다.
#[wasm_bindgen]
pub fn tg_state(src: &str, marking_json: &str) -> String {
    match tg_context(src, marking_json) {
        Ok((net, marking)) => {
            let s = srn_core::program::token_game_state(&net, &marking);
            serde_json::to_string(&s).unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
        }
        Err(e) => format!(r#"{{"error":"{e}"}}"#),
    }
}

/// 토큰 게임: 전이를 발화시키고 새 상태를 반환한다.
#[wasm_bindgen]
pub fn tg_fire(src: &str, marking_json: &str, transition: &str) -> String {
    match tg_context(src, marking_json) {
        Ok((net, marking)) => match srn_core::program::token_game_fire(&net, &marking, transition) {
            Ok(next) => {
                let s = srn_core::program::token_game_state(&net, &next);
                serde_json::to_string(&s).unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
            }
            Err(e) => format!(r#"{{"error":"{e}"}}"#),
        },
        Err(e) => format!(r#"{{"error":"{e}"}}"#),
    }
}

fn tg_context(src: &str, marking_json: &str) -> Result<(srn_core::model::Net, Vec<u32>), String> {
    let (net, _) = srn_core::program::compile_net(src)?;
    let marking: Vec<u32> = serde_json::from_str(marking_json).map_err(|e| e.to_string())?;
    if marking.len() != net.places.len() {
        return Err("마킹 크기가 장소 수와 다릅니다".into());
    }
    Ok((net, marking))
}
