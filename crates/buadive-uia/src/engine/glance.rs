//! Une fenêtre travaille-t-elle encore ? Lecture étroite, sans le filtre « visible à l'écran » : la fenêtre peut être recouverte.
use crate::types::Glance;
use anyhow::{Context, Result};
use windows::core::VARIANT;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;

const ROLES: [UIA_CONTROLTYPE_ID; 5] = [UIA_ButtonControlTypeId, UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_ProgressBarControlTypeId];
/// Une très longue conversation : au-delà, on ne lit pas la suite.
const MOST: i32 = 1_500;

pub fn glance(automation: &IUIAutomation, hwnd: HWND, title: String, known: &[String]) -> Result<Glance> {
    unsafe {
        // Quatre propriétés seulement : chaque valeur demandée coûte un aller-retour dans le navigateur.
        let cache = automation.CreateCacheRequest()?;
        for p in [UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_ValueValuePropertyId, UIA_IsPasswordPropertyId, UIA_RangeValueValuePropertyId, UIA_RangeValueMaximumPropertyId] { cache.AddProperty(p)?; }
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let mut cond = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(ROLES[0].0))?;
        for r in &ROLES[1..] { cond = automation.CreateOrCondition(&cond, &automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(r.0))?)?; }
        let root = automation.ElementFromHandle(hwnd).context("window gone")?;
        let all = root.FindAllBuildCache(TreeScope_Subtree, &cond, &cache)?;
        let mut out = Glance { title, ..Default::default() };
        let mut bar = String::new();
        for i in 0..all.Length()?.min(MOST) {
            let Ok(e) = all.GetElement(i) else { continue };
            let Ok(kind) = e.CachedControlType() else { continue };
            let name = || e.CachedName().map(|n| n.to_string().trim().to_lowercase()).unwrap_or_default();
            let value = || e.GetCachedPropertyValue(UIA_ValueValuePropertyId).ok().and_then(|v| windows::core::BSTR::try_from(&v).ok()).map(|v| v.to_string()).unwrap_or_default();
            let number = |p| e.GetCachedPropertyValue(p).ok().and_then(|v| f64::try_from(&v).ok());
            if kind == UIA_ButtonControlTypeId { let n = name(); if known.contains(&n) { out.buttons.push(n); } }
            else if kind == UIA_DocumentControlTypeId { if out.address.is_empty() { let v = value(); if v.starts_with("http") { out.address = v; } } }
            else if kind == UIA_ProgressBarControlTypeId { if let Some(v) = number(UIA_RangeValueValuePropertyId) { let top = number(UIA_RangeValueMaximumPropertyId).filter(|m| *m > 0.).unwrap_or(100.); out.progress = Some((v / top * 100.).clamp(0., 100.) as f32); } }
            else if !e.CachedIsPassword().is_ok_and(|p| p.as_bool()) {
                let n = name();
                // La barre d'adresse donne l'adresse. D'un champ ordinaire, seul le nom compte, jamais ce qui y est écrit.
                if ["adresse", "address"].iter().any(|w| n.contains(w)) { bar = value(); } else if n.chars().count() <= 80 { out.fields.push(n); }
            }
        }
        if out.address.is_empty() { out.address = bar; }
        Ok(out)
    }
}
