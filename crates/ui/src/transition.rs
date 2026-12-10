//! Transições curtas dentro das janelas (trocar de visão, abrir uma pasta…).
//!
//! O estado do app já é o novo desde o primeiro quadro; a transição só diz quanto
//! do caminho visual já foi feito, para o app esmaecer ou deslizar o conteúdo.
//! Com as animações desligadas (Preferências ▸ Aparência, ou "Reduzir efeitos"),
//! o andamento é sempre 1: tudo aparece de uma vez.

use std::time::{Duration, Instant};

/// Uma transição em andamento (ou parada).
#[derive(Clone, Copy, Debug, Default)]
pub struct Transition {
    start: Option<Instant>,
    dur: Duration,
    /// When the last frame drew it (see [`Transition::tick`]).
    last: Option<Instant>,
    /// Um valor livre do app (ex.: o sentido do deslize: -1 voltar, +1 avançar).
    pub dir: f32,
}

/// Depuração: GLOVE_SLOW_ANIM=N deixa as transições N vezes mais lentas (para ver e
/// capturar o meio do movimento).
/// The most a transition moves on between two frames.
const MAX_STEP: Duration = Duration::from_millis(25);

fn slow_factor() -> f32 {
    static F: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *F.get_or_init(|| std::env::var("GLOVE_SLOW_ANIM").ok().and_then(|v| v.parse().ok()).filter(|f: &f32| *f >= 1.0).unwrap_or(1.0))
}

/// Curva suave (começa e termina devagar).
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Curva que sai rápido e chega devagar (o "ease-out" do Mac).
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

impl Transition {
    /// Começa agora, durando `dur` (não começa com as animações desligadas).
    pub fn begin(&mut self, dur: Duration, dir: f32) {
        self.dir = dir;
        self.dur = dur.mul_f32(slow_factor());
        self.start = glove_config::window_animations().then(Instant::now);
        self.last = None;
    }

    /// Andamento linear de 0 a 1 no instante `now` (1 sem transição).
    pub fn progress_at(&self, now: Instant) -> f32 {
        match self.start {
            Some(s) if !self.dur.is_zero() => (now.saturating_duration_since(s).as_secs_f32() / self.dur.as_secs_f32()).min(1.0),
            _ => 1.0,
        }
    }

    pub fn progress(&self) -> f32 {
        self.progress_at(Instant::now())
    }

    /// Ainda correndo?
    pub fn running(&self) -> bool {
        self.progress() < 1.0
    }

    /// Para já (o conteúdo fica no estado final).
    pub fn stop(&mut self) {
        self.start = None;
    }

    /// O andamento com a curva de saída; enquanto corre, pede o próximo quadro.
    pub fn tick(&mut self, ui: &mut crate::Ui) -> f32 {
        // A late frame (the first one of a new view, a busy moment) does not make the motion
        // jump: the clock moves on at most a frame and a half per frame drawn, so the items
        // slow down for a moment instead of skipping part of the way.
        let now = Instant::now();
        if let (Some(s), Some(last)) = (self.start.as_mut(), self.last) {
            let gap = now.saturating_duration_since(last);
            if gap > MAX_STEP {
                *s += gap - MAX_STEP;
            }
        }
        self.last = Some(now);
        let p = self.progress_at(now);
        if p < 1.0 {
            ui.wake_after(Duration::from_millis(16));
        } else {
            self.start = None;
        }
        ease_out(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_is_done() {
        let t = Transition::default();
        assert_eq!(t.progress(), 1.0);
        assert!(!t.running());
    }

    #[test]
    fn runs_from_zero_to_one_and_off_is_instant() {
        glove_config::set_reduce_effects(false);
        glove_config::set_window_animations(true);
        let mut t = Transition::default();
        t.begin(Duration::from_millis(200), 1.0);
        let s = t.start.unwrap();
        assert_eq!(t.progress_at(s), 0.0);
        assert!((t.progress_at(s + Duration::from_millis(100)) - 0.5).abs() < 1e-3);
        assert_eq!(t.progress_at(s + Duration::from_millis(250)), 1.0);

        // Desligadas: aparece de uma vez.
        glove_config::set_window_animations(false);
        t.begin(Duration::from_millis(200), 1.0);
        assert_eq!(t.progress(), 1.0);
        glove_config::set_window_animations(true);
        glove_config::set_reduce_effects(true);
        t.begin(Duration::from_millis(200), 1.0);
        assert_eq!(t.progress(), 1.0);
        glove_config::set_reduce_effects(false);
    }

    #[test]
    fn curves_end_at_the_ends() {
        assert_eq!(smooth(0.0), 0.0);
        assert_eq!(smooth(1.0), 1.0);
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5);
    }
}
