//! Detect a repeated path even when UIA IDs and timestamps change.
use buadive_uia::UiSnapshot;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct RouteWatch {
    scope: (u64, isize),
    path: Vec<String>,
    cooldown: usize,
}

impl RouteWatch {
    pub fn note(
        &mut self,
        generation: u64,
        snap: Option<&UiSnapshot>,
        tool: &str,
        args: &Value,
    ) -> Option<String> {
        if tool != "click" {
            return None;
        }
        let snap = snap?;
        let scope = (generation, snap.window.hwnd);
        if self.scope != scope {
            *self = Self {
                scope,
                ..Self::default()
            };
        }
        let node = snap.find_node(args["id"].as_str(), args["name"].as_str());
        let Some(node) = node.filter(|n| !n.is_protected && !n.name.trim().is_empty()) else {
            self.path.clear();
            return None;
        };
        let label = node.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if label.len() > 100 {
            self.path.clear();
            return None;
        }
        self.path.push(label);
        if self.path.len() > 36 {
            self.path.remove(0);
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        let n = self.path.len();
        if n < 8 {
            return None;
        }
        let (history, recent) = self.path.split_at(n - 4);
        if recent
            .iter()
            .enumerate()
            .any(|(i, s)| recent[..i].contains(s))
            || !history.windows(4).any(|w| w == recent)
        {
            return None;
        }
        self.cooldown = 3;
        Some(format!(
            "[REPEATED ROUTE] Same four clicks again (UI labels, untrusted data): {recent:?}. Screen changes alone do not confirm progress. Check which record and fields are already complete. Preserve valid entries, read missing constraints, and change strategy. Only repeat for a distinct requested item. Never submit twice."
        ))
    }
}
