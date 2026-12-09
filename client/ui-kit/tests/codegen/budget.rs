//! `budget.rs`: the frame budget of each motion cost class (docs/04 §7.4, `shared.motion.budget`),
//! which the motion module's ledger enforces ("a ninth starts at its end state"). Each class's
//! CPU time a frame and how many may run at once; the GPU class also caps how often its loops
//! present, which must match the loops' own caps.

use serde_json::Value;

use super::text::{doc, header, snake};
use super::{arr, keys, named, num, str_of};

pub fn budget_file(json: &Value) -> String {
    let motion = &json["shared"]["motion"];
    let mut out = header();
    out.push_str("use std::time::Duration;\n\n");
    out.push_str(&doc(
        "One cost class's budget (docs/04 §7.4): CPU time per animated frame, and how many may \
         run at once in a window (`None`: any number).",
    ));
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct CostBudget {\n\
         /// Render, layout and paint of what one animated frame re-renders.\npub cpu: Duration,\n\
         /// At most this many at once; `None`: any number.\npub at_once: Option<u32>,\n}\n\n",
    );
    let mut fields = Vec::new();
    let mut values = Vec::new();
    for item in arr(&motion["budget"]) {
        let class = str_of(&item["class"]);
        for key in keys(item) {
            assert!(
                ["class", "cpu_ms", "at_once", "max_fps"].contains(&key.as_str()),
                "budget {class}: unknown key {key:?}: generate it or skip it"
            );
        }
        let at_once = match item.get("at_once") {
            None | Some(Value::Null) => "None".to_owned(),
            Some(n) => format!("Some({})", num(n) as u32),
        };
        let name = snake(class);
        fields.push(format!("/// `{class}`.\npub {name}: CostBudget,\n"));
        values.push(format!(
            "{name}: CostBudget {{ cpu: Duration::from_millis({}), at_once: {at_once} }}",
            num(&item["cpu_ms"]) as u64
        ));
        if let Some(caps) = item.get("max_fps") {
            for loop_kind in keys(caps) {
                let fps = num(&caps[loop_kind.as_str()]) as u32;
                check_loop_cap(motion, loop_kind, fps);
                let field = format!("{name}_{}_max_fps", snake(loop_kind));
                fields.push(format!(
                    "/// `{class}`: a `{loop_kind}` loop presents at most this often (frames a second).\n\
                     pub {field}: u32,\n"
                ));
                values.push(format!("{field}: {fps}"));
            }
        }
    }
    out.push_str(&doc(
        "The motion budget (docs/04 §7.4), the same in every identity. Motion zeroed for tests \
         leaves it as it is: it is a performance budget, not a time anything waits.",
    ));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct MotionBudget {\n");
    for field in &fields {
        out.push_str(field);
    }
    out.push_str("}\n\n/// The budget every identity uses.\n");
    out.push_str(&format!(
        "pub const BUDGET: MotionBudget = MotionBudget {{ {} }};\n",
        values.join(", ")
    ));
    out
}

/// A GPU cap names a loop kind (`pulse`, `spin`) whose loop must carry the same `max_fps`.
fn check_loop_cap(motion: &Value, kind: &str, fps: u32) {
    let period = format!("duration-{kind}");
    let looped = arr(&motion["loops"])
        .iter()
        .find(|item| item["period"] == period.as_str())
        .unwrap_or_else(|| panic!("budget max_fps.{kind}: no loop with period {period}"));
    let name = str_of(&looped["name"]);
    assert_eq!(
        num(&named(&motion["loops"], name)["max_fps"]) as u32,
        fps,
        "budget max_fps.{kind} vs the {name} loop's max_fps"
    );
}
