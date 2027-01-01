pub mod annotate;
pub mod answer;
pub mod apps;
#[cfg(unix)]
mod caption;
pub mod clipboard;
pub mod cv_watch;
#[cfg(windows)]
pub mod desk;
#[cfg(windows)]
pub mod glass;
#[cfg(windows)]
pub mod hands;
pub mod squares;

pub fn window_exists(hwnd: isize) -> bool {
    #[cfg(windows)]
    return desk::alive(hwnd);
    #[cfg(not(windows))]
    return hwnd != 0;
}
pub mod input;
pub mod lens;
pub mod overlay;
#[cfg(windows)]
mod panel;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod panel;
#[cfg(unix)]
mod placement;
pub mod screenshot;
pub mod sentinel;
pub mod som;
pub mod typing;
pub mod typography;

pub use annotate::{clear_screen_annotations, show_screen_annotations, AnnotationItem};
pub use answer::{hide_tries, set_answer_style, show_tries};
#[cfg(windows)]
pub use answer::forget_place;
/// Ailleurs, la réponse suit déjà le pointeur.
#[cfg(not(windows))]
pub fn forget_place() {}
pub use apps::{AppCatalog, FileEntry, InstalledApp};
#[cfg(unix)]
pub use caption::{clear_caption, reading_time, show_caption, stream_caption};
#[cfg(windows)]
pub use answer::{clear_caption, reading_time, show_caption, stream_caption};
pub use clipboard::{
    clipboard_image, clipboard_read, copied_text, clipboard_write_files, clipboard_write_image_file, clipboard_write_image_rgba,
    clipboard_write_text, ClipboardContent,
};
pub use cv_watch::{
    capture_cv_frame, capture_cv_region, wait_for_visual_transition,
    wait_for_visual_transition_cancellable, CropFrameMeta, CvTransitionReport, FrameDelta,
    LumaFrame,
};
pub use input::{
    catmull_rom_resample, compute_eased_relative_steps, compute_relative_drag_steps,
    confirm_dialog_hwnd, escape_held, escape_pressed, game_running, GameScope, cursor_pos, emergency_release_all_inputs, ensure_foreground_pointer_allowed,
    ensure_not_confirm_dialog, focus_window_by_hwnd, foreground_window_rect, generate_arc_points,
    generate_ellipse_points, generate_star_points, held_inputs_count, hold_key, hover_point,
    is_confirm_dialog_protected, is_synthetic_escape_active, manage_window_hwnd, mouse_click, play_pointer, tap, trace, trace_paced,
    mouse_drag, mouse_drag_cancellable, mouse_drag_drop, mouse_drag_ext, mouse_draw_strokes,
    mouse_scroll, relative_move, send_hotkey, set_confirm_dialog_hwnd, subdivide_polyline,
    type_unicode_text, BatchCursorScope, DragOptions, EaseCurve, MouseButton, WindowAction,
};
pub use lens::{
    classify_lens_stroke, DiveLensStore, LensGesture, LensMode, LensSelection, MonitorBinding,
};
pub use overlay::{CursorAnimator, CursorState};
#[cfg(windows)]
pub use screenshot::duplication::{FastCamera, Urgent};
pub use screenshot::{
    capture_exact, capture_raw_bgra_frame, capture_screenshot, capture_screenshot_with_som, capture_snippet,
    capture_snippet_sized, RawBgraFrame, ScreenResolution, ScreenshotResult, ScreenshotScope,
    SnippetResult,
};
pub use som::{
    apply_set_of_mark, candidates_to_number_annotations, format_som_legend, stamp_set_of_mark_jpeg,
    stamp_set_of_mark_on_pixmap, SomCandidate, MAX_SOM_BADGES,
};
