//! Simulation time from TDIS, as FloPy's `ModelTime`: periods, time steps and the time at the
//! end of every step, computed in FloPy's operation order so the values are bit-identical.
use crate::package::Package;
use crate::sim::{Model, Simulation};
use crate::value::Value;

/// Period lengths, steps and multipliers of a simulation, with the steady-state flag of
/// each period for one model.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelTime {
    /// Length of each stress period.
    pub perlen: Vec<f64>,
    /// Time steps in each period.
    pub nstp: Vec<usize>,
    /// Step-length multiplier of each period.
    pub tsmult: Vec<f64>,
    /// unknown, seconds, minutes, hours, days or years.
    pub time_units: String,
    /// START_DATE_TIME as written in TDIS, when given.
    pub start_datetime: Option<String>,
    /// Steady state per period, when known.
    pub steady_state: Option<Vec<bool>>,
}

/// FloPy's normalised unit: the unit names MODFLOW 6 accepts, in any case, or their first
/// letter. FloPy matches other spellings by string similarity; flors calls them unknown.
pub fn parse_time_units(units: Option<&str>) -> String {
    const UNITS: [&str; 6] = ["unknown", "seconds", "minutes", "hours", "days", "years"];
    let u = units.unwrap_or("unknown").to_ascii_lowercase();
    let hit = match u.len() {
        1 => UNITS.iter().find(|v| v.starts_with(&u)),
        _ => UNITS.iter().find(|v| **v == u),
    };
    hit.unwrap_or(&"unknown").to_string()
}

fn steps(t: &ModelTime) -> (Vec<f64>, Vec<f64>, Vec<(usize, usize)>) {
    let (mut delt, mut pertim, mut ks) = (Vec::new(), Vec::new(), Vec::new());
    for (per, &nstp) in t.nstp.iter().enumerate() {
        let (perlen, tsmult) = (t.perlen[per], t.tsmult[per]);
        let mut pt = 0.0;
        for stp in 0..nstp {
            let dt = if stp > 0 {
                delt.last().copied().unwrap_or(0.0) * tsmult
            } else if tsmult != 1.0 {
                perlen * (tsmult - 1.0) / (tsmult.powf(nstp as f64) - 1.0)
            } else {
                perlen / nstp as f64
            };
            pt += dt;
            delt.push(dt);
            ks.push((per, stp));
            pertim.push(pt);
        }
    }
    (delt, pertim, ks)
}

impl ModelTime {
    /// Time from period lengths, steps and multipliers, units unknown.
    pub fn new(perlen: Vec<f64>, nstp: Vec<usize>, tsmult: Vec<f64>) -> Self {
        ModelTime {
            perlen,
            nstp,
            tsmult,
            time_units: parse_time_units(None),
            start_datetime: None,
            steady_state: None,
        }
    }

    /// Time from a TDIS package's PERIODDATA, TIME_UNITS and START_DATE_TIME; `None` when
    /// PERIODDATA is missing or a row is not three numbers.
    pub fn from_tdis(tdis: &Package) -> Option<Self> {
        let rows = tdis.get_rows("perioddata")?;
        let (mut perlen, mut nstp, mut tsmult) = (Vec::new(), Vec::new(), Vec::new());
        for r in rows {
            let [a, b, c] = r.as_slice() else {
                return None;
            };
            perlen.push(a.as_f64()?);
            nstp.push(b.as_f64()? as usize);
            tsmult.push(c.as_f64()?);
        }
        let word = |n: &str| match tdis.get(n) {
            Some(Value::Str(s)) => Some(s.clone()),
            _ => None,
        };
        let mut t = ModelTime::new(perlen, nstp, tsmult);
        t.time_units = parse_time_units(word("time_units").as_deref());
        t.start_datetime = word("start_date_time");
        Some(t)
    }

    /// Steady-state flags as FloPy's `modeltime` sets them from a model's STO package: all
    /// steady without STO; with STO a period is steady from a STEADY-STATE block until a
    /// TRANSIENT block, and transient before the first STEADY-STATE block.
    pub fn with_steady_state(mut self, model: &Model) -> Self {
        let n = self.perlen.len();
        let Some(sto) = model.packages.iter().find(|p| p.package_type() == "sto") else {
            self.steady_state = Some(vec![true; n]);
            return self;
        };
        let on = |k: usize, name: &str| matches!(sto.get_in(k + 1, name), Some(Value::Flag(true)));
        let any_ss = (0..n).any(|k| on(k, "steady-state"));
        let mut last = false;
        let flags = (0..n)
            .map(|k| {
                if on(k, "steady-state") {
                    last = true;
                } else if on(k, "transient") {
                    last = false;
                }
                any_ss && last
            })
            .collect();
        self.steady_state = Some(flags);
        self
    }

    /// Number of stress periods.
    pub fn nper(&self) -> usize {
        self.perlen.len()
    }

    /// `(perlen, nstp, tsmult)` per period, FloPy's `perioddata`.
    pub fn perioddata(&self) -> Vec<(f64, usize, f64)> {
        (0..self.nper())
            .map(|i| (self.perlen[i], self.nstp[i], self.tsmult[i]))
            .collect()
    }

    /// Simulation time at the end of every time step (a running sum of step lengths, as
    /// numpy's `add.accumulate`).
    pub fn totim(&self) -> Vec<f64> {
        let mut sum = 0.0;
        steps(self)
            .0
            .iter()
            .map(|d| {
                sum += d;
                sum
            })
            .collect()
    }

    /// Time since the start of its period at the end of every time step.
    pub fn pertim(&self) -> Vec<f64> {
        steps(self).1
    }

    /// Zero-based `(period, step)` of every time step.
    pub fn kper_kstp(&self) -> Vec<(usize, usize)> {
        steps(self).2
    }

    /// Length of every time step, as FloPy derives it from `totim` differences.
    pub fn tslen(&self) -> Vec<f64> {
        let t = self.totim();
        (0..t.len())
            .map(|i| if i == 0 { t[0] } else { t[i] - t[i - 1] })
            .collect()
    }

    /// Total time at the end (or with `start`, the start) of zero-based period `kper`, or of
    /// its step `kstp`; `None` past the simulation (FloPy's `get_elapsed_time`).
    pub fn get_elapsed_time(&self, kper: usize, kstp: Option<usize>, start: bool) -> Option<f64> {
        let (per, stp) = match (kstp, start) {
            (None, false) => (kper, self.nstp.get(kper)?.checked_sub(1)?),
            (None, true) => {
                let p = kper.checked_sub(1)?;
                (p, self.nstp.get(p)?.checked_sub(1)?)
            }
            (Some(s), false) => (kper, s),
            (Some(s), true) => (kper, s.checked_sub(1)?),
        };
        let i = self.kper_kstp().iter().position(|k| *k == (per, stp))?;
        Some(self.totim()[i])
    }

    /// The zero-based `(period, step)` holding total time `totim`: the first step ending at
    /// or after it; `None` outside (0, end] (FloPy's `intersect` with `forgive`).
    pub fn intersect(&self, totim: f64) -> Option<(usize, usize)> {
        let t = self.totim();
        if totim <= 0.0 || totim > *t.last()? {
            return None;
        }
        let i = t.iter().position(|x| *x >= totim)?;
        Some(self.kper_kstp()[i])
    }
}

impl Simulation {
    /// Time of the simulation as one model sees it (FloPy's `model.modeltime`): TDIS
    /// periods with that model's steady-state flags. `None` without TDIS period data or
    /// such a model.
    pub fn modeltime(&self, model: &str) -> Option<ModelTime> {
        let m = self.get_model(model)?;
        Some(ModelTime::from_tdis(&self.tdis)?.with_steady_state(m))
    }
}
