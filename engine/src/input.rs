//! Per-frame input state: which keys are held + accumulated mouse motion.
//! Filled by the engine loop, read by the `Game` in `update`.

use std::collections::HashSet;

pub use winit::keyboard::KeyCode as Key;

#[derive(Default)]
pub struct InputState {
    held: HashSet<Key>,
    /// Mouse motion accumulated since the last frame (raw device pixels).
    pub mouse_dx: f32,
    pub mouse_dy: f32,
}

impl InputState {
    pub fn set_key(&mut self, key: Key, pressed: bool) {
        if pressed {
            self.held.insert(key);
        } else {
            self.held.remove(&key);
        }
    }

    pub fn pressed(&self, key: Key) -> bool {
        self.held.contains(&key)
    }

    pub fn add_mouse(&mut self, dx: f32, dy: f32) {
        self.mouse_dx += dx;
        self.mouse_dy += dy;
    }

    /// Clear per-frame deltas (called by the engine after each frame).
    pub fn end_frame(&mut self) {
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
    }
}
