//! Luce e colori del cielo secondo l'ora.
//!
//! Gli script dicono che il giorno va dalle 3 alle 21 e che il sole tramonta verso x negative.
//! I colori sono scelti a occhio, tranne quelli dei miracoli, che vengono dai file del gioco.

use bw2_formats::sky::Sky;
use glam::Vec3;

const DAWN: f32 = 3.0;
const DAY: f32 = 18.0;

/// Che cosa serve agli shader. Le luci moltiplicano quelle di mezzogiorno.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Da dove arriva la luce principale: il sole, o la luna.
    pub from: Vec3,
    /// Dove sta il sole, anche sotto l'orizzonte.
    pub sun: Vec3,
    pub colour: Vec3,
    pub ambient: Vec3,
    pub horizon: Vec3,
    pub zenith: Vec3,
    /// Quanto si vedono le stelle.
    pub night: f32,
}

impl Default for Light {
    fn default() -> Self {
        Self::at(12.0)
    }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Light {
    pub fn at(hour: f32) -> Self {
        let a = (hour - DAWN).rem_euclid(24.0);
        // La notte è più corta del giorno: di là dall'orizzonte il sole va più in fretta.
        let a = if a < DAY {
            a / DAY
        } else {
            1.0 + (a - DAY) / (24.0 - DAY)
        } * std::f32::consts::PI;
        let sun = Vec3::new(a.cos(), a.sin(), 0.55 * a.sin()).normalize();
        let high = sun.y;
        let day = smooth(-0.06, 0.16, high);
        let moon = smooth(0.06, 0.25, -high);
        let warm = Vec3::new(1.0, 0.52, 0.24).lerp(Vec3::ONE, smooth(0.0, 0.4, high));
        let dusk = (-(high / 0.2).powi(2)).exp();
        let lit = smooth(-0.15, 0.25, high);
        let mix = |night: [f32; 3], dusky: [f32; 3], noon: [f32; 3]| {
            let base = Vec3::from(night).lerp(noon.into(), lit);
            base.lerp(dusky.into(), dusk * 0.8)
        };
        Self {
            from: if high > 0.0 { sun } else { -sun },
            sun,
            colour: warm * day + Vec3::new(0.16, 0.2, 0.3) * moon,
            ambient: mix([0.22, 0.28, 0.42], [0.62, 0.52, 0.54], [1.0; 3]),
            horizon: mix([0.03, 0.05, 0.1], [0.78, 0.42, 0.24], [0.42, 0.6, 0.78]),
            zenith: mix([0.008, 0.012, 0.035], [0.2, 0.19, 0.36], [0.13, 0.3, 0.6]),
            night: smooth(0.05, 0.3, -high),
        }
    }

    /// Mescola il cielo di un miracolo.
    pub fn under(self, sky: &Sky, much: f32) -> Self {
        let haze = Vec3::from(sky.haze);
        let from = Vec3::from(sky.from).normalize_or(self.from);
        Self {
            from: self.from.lerp(from, much).normalize_or(from),
            sun: self.sun,
            colour: self.colour.lerp(Vec3::from(sky.light), much),
            ambient: self.ambient.lerp(Vec3::from(sky.ambient) * 2.0, much),
            horizon: self.horizon.lerp(haze, much),
            zenith: self.zenith.lerp(haze * 0.4, much),
            night: self.night * (1.0 - much),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_rises_and_sets_when_the_scripts_say() {
        let (dawn, noon, dusk) = (Light::at(3.2), Light::at(12.0), Light::at(20.77));
        assert!(dawn.sun.x > 0.9 && dusk.sun.x < -0.9);
        assert!((0.0..0.1).contains(&dusk.sun.y) && noon.sun.y > 0.8);
        assert!(dusk.colour.x > dusk.colour.z * 2.0, "{dusk:?}");
        assert!(noon.colour.distance(Vec3::ONE) < 1e-5 && noon.ambient.distance(Vec3::ONE) < 1e-2);
        let night = Light::at(0.0);
        assert!(night.sun.y < -0.8 && night.from.y > 0.8 && night.night > 0.99);
        assert!(night.colour.max_element() < 0.4);
    }

    #[test]
    fn light_never_jumps() {
        for i in 0..2400 {
            let (a, b) = (
                Light::at(i as f32 / 100.0),
                Light::at((i + 1) as f32 / 100.0),
            );
            let far = a.colour.distance(b.colour)
                + a.ambient.distance(b.ambient)
                + a.horizon.distance(b.horizon);
            assert!(far < 0.05, "{i}: {far}");
        }
    }
}
