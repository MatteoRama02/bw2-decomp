//! Telecamera delle scene: spostamenti nel tempo e percorsi a punti.

pub type Vec3 = [f32; 3];

/// Campo visivo normale del gioco, in gradi: è il valore a cui tornano gli script.
pub const DEFAULT_LENS: f32 = 70.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub eye: Vec3,
    pub focus: Vec3,
    pub lens: f32,
    pub roll: f32,
}

/// Frazione percorsa al tempo `t`: accelera per `ease_in` secondi e frena negli ultimi `ease_out`.
pub fn progress(t: f32, duration: f32, ease_in: f32, ease_out: f32) -> f32 {
    if t >= duration {
        return 1.0;
    }
    let shrink = (duration / (ease_in + ease_out).max(duration)).max(0.0);
    let (a, b) = (ease_in.max(0.0) * shrink, ease_out.max(0.0) * shrink);
    let speed = 1.0 / (duration - (a + b) / 2.0);
    if t < a {
        speed * t * t / (2.0 * a)
    } else if t > duration - b {
        1.0 - speed * (duration - t).powi(2) / (2.0 * b)
    } else {
        speed * (t - a / 2.0)
    }
}

/// Un valore che si sposta verso una meta.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Glide<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    elapsed: f32,
    duration: f32,
    ease: (f32, f32),
}

impl<const N: usize> Glide<N> {
    pub fn still(value: [f32; N]) -> Self {
        Self {
            from: value,
            to: value,
            elapsed: 0.0,
            duration: 0.0,
            ease: (0.0, 0.0),
        }
    }
    pub fn go(&mut self, to: [f32; N], duration: f32, ease: (f32, f32)) {
        *self = Self {
            from: self.value(),
            to,
            elapsed: 0.0,
            duration: duration.max(0.0),
            ease,
        };
    }
    pub fn value(&self) -> [f32; N] {
        let k = progress(self.elapsed, self.duration, self.ease.0, self.ease.1);
        if k >= 1.0 {
            return self.to;
        }
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
    pub fn done(&self) -> bool {
        self.elapsed >= self.duration
    }
    pub fn advance(&mut self, dt: f32) {
        self.elapsed += dt;
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Path {
    /// Posizione, punto osservato e istante di arrivo.
    keys: Vec<(Vec3, Vec3, f32)>,
    playing: Option<(f32, f32, f32)>,
}

impl Path {
    pub fn queue(&mut self, eye: Vec3, focus: Vec3, seconds: f32) {
        let start = self.keys.last().map_or(0.0, |k| k.2);
        self.keys.push((eye, focus, start + seconds.max(0.0)));
    }
    /// Il percorso parte da dove si trova la telecamera, salvo che il primo punto abbia durata zero.
    pub fn play(&mut self, eye: Vec3, focus: Vec3, ease_in: f32, ease_out: f32) {
        if self.keys.first().is_some_and(|k| k.2 > 0.0) {
            self.keys.insert(0, (eye, focus, 0.0));
        }
        self.playing = (!self.keys.is_empty()).then_some((0.0, ease_in, ease_out));
    }
    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }
    /// Avanza e restituisce posizione e punto osservato.
    pub fn advance(&mut self, dt: f32) -> Option<(Vec3, Vec3)> {
        let (elapsed, ease_in, ease_out) = self.playing.as_mut()?;
        *elapsed += dt;
        let total = self.keys.last()?.2;
        let t = progress(*elapsed, total, *ease_in, *ease_out) * total;
        if *elapsed >= total {
            self.playing = None;
        }
        Some((self.sample(t, |k| k.0), self.sample(t, |k| k.1)))
    }
    /// Curva morbida che passa per tutti i punti.
    fn sample(&self, t: f32, point: impl Fn(&(Vec3, Vec3, f32)) -> Vec3) -> Vec3 {
        let k = &self.keys;
        let last = k.len() - 1;
        let next = k.iter().position(|k| k.2 > t).unwrap_or(last);
        if next == 0 || t >= k[last].2 {
            return point(&k[next]);
        }
        let i = next - 1;
        let slope = |n: usize| -> Vec3 {
            let (a, b) = (n.saturating_sub(1), (n + 1).min(last));
            let span = (k[b].2 - k[a].2).max(1e-6);
            std::array::from_fn(|c| (point(&k[b])[c] - point(&k[a])[c]) / span)
        };
        let (p, q, m, n) = (point(&k[i]), point(&k[next]), slope(i), slope(next));
        let h = k[next].2 - k[i].2;
        let u = (t - k[i].2) / h;
        let (u2, u3) = (u * u, u * u * u);
        std::array::from_fn(|c| {
            (2.0 * u3 - 3.0 * u2 + 1.0) * p[c]
                + (u3 - 2.0 * u2 + u) * h * m[c]
                + (3.0 * u2 - 2.0 * u3) * q[c]
                + (u3 - u2) * h * n[c]
        })
    }
}
