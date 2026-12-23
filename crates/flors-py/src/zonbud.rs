//! Zone budgets for `flors.ZoneBudget6` and `flors.ZoneFile6`: writing the zbud6 files,
//! running zbud6 and reading its CSV. The record arrays are built in Python.
use crate::err::{open_err, query_err};
use crate::heads::matrix;
use flors::zonebudget::{ZbFile, Zone, ZoneBudget6, ZoneBudgetTable as Table, ZoneFile6};
use numpy::PyArray2;
use pyo3::prelude::*;
use std::path::PathBuf;

/// The zones of one zone file: values in C order, the array shape, LAYERED or not.
type Zones = (Vec<i64>, Vec<usize>, bool);

fn zone_file(z: Zones) -> PyResult<ZoneFile6> {
    let mut f = ZoneFile6::new(z.0, z.1).map_err(query_err)?;
    f.layered = z.2;
    Ok(f)
}

/// Write one zone file to `path`.
#[pyfunction]
pub fn zonbud_write_zone(path: PathBuf, zones: Zones, line_length: usize) -> PyResult<()> {
    let text = zone_file(zones)?.render(line_length).map_err(query_err)?;
    std::fs::write(path, text).map_err(open_err)
}

/// Write the zone file (when `zones` is given) and the name file. `entries` are the
/// (kind, file) pairs in the order FloPy's `package_dict` holds them; the ZON file is a
/// name in `model_ws`, BUD and GRB files are paths as given.
#[pyfunction]
#[pyo3(signature = (name, model_ws, extension, entries, zones, line_length))]
pub fn zonbud_write_input(
    name: &str,
    model_ws: PathBuf,
    extension: &str,
    entries: Vec<(String, String)>,
    zones: Option<Zones>,
    line_length: usize,
) -> PyResult<()> {
    let mut zb = ZoneBudget6::new(name, model_ws, "zbud6", extension);
    let mut zones = zones;
    for (kind, file) in entries {
        match ZbFile::parse(&kind).map_err(query_err)? {
            ZbFile::Zon => {
                let z = zones.take().ok_or_else(|| query_err(no_zones()))?;
                zb.add_zone_file(zone_file(z)?);
                if let Some(z) = zb.zon.as_mut() {
                    z.filename = file;
                }
            }
            k => zb.set_file(k, file).map_err(query_err)?,
        }
    }
    if let Some(z) = &zb.zon {
        z.render(line_length).map_err(query_err)?;
    }
    zb.write_input(line_length).map_err(open_err)
}

fn no_zones() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, "ZON entry without zones")
}

/// Run zbud6 on `nam_file` in `model_ws`: (normal termination, output lines).
#[pyfunction]
pub fn zonbud_run(
    exe_name: &str,
    nam_file: &str,
    model_ws: PathBuf,
    silent: bool,
) -> PyResult<(bool, Vec<String>)> {
    let zb = ZoneBudget6::new("zonebud", model_ws, exe_name, ".zbnam");
    zb.run_model(None, Some(nam_file), silent).map_err(open_err)
}

/// Columns of a zone budget table: has totim, zone fields, totim, time_step,
/// stress_period, names, and one row of zone values per record.
type Columns<'py> = (
    bool,
    Vec<String>,
    Vec<f64>,
    Vec<i64>,
    Vec<i64>,
    Vec<String>,
    Bound<'py, PyArray2<f64>>,
);

fn columns<'py>(py: Python<'py>, t: &Table) -> PyResult<Columns<'py>> {
    let r = &t.records;
    let values = matrix(
        py,
        r.iter().map(|x| x.values.clone()).collect(),
        t.zone_names.len(),
    )?;
    Ok((
        t.has_totim,
        t.zone_names.clone(),
        r.iter().map(|x| x.totim).collect(),
        r.iter().map(|x| x.time_step).collect(),
        r.iter().map(|x| x.stress_period).collect(),
        r.iter().map(|x| x.name.clone()).collect(),
        values,
    ))
}

/// zbud6's CSV output read into FloPy's zone budget table.
#[pyclass(module = "flors._flors", frozen)]
pub struct ZoneBudgetTable {
    inner: Table,
}

#[pymethods]
impl ZoneBudgetTable {
    /// Read `path`; `aliases` are (zone, name) pairs.
    #[new]
    fn new(path: PathBuf, aliases: Vec<(i64, String)>) -> PyResult<Self> {
        Ok(ZoneBudgetTable {
            inner: Table::read_csv(path, &aliases).map_err(open_err)?,
        })
    }

    /// Every column of the table.
    fn columns<'py>(&self, py: Python<'py>) -> PyResult<Columns<'py>> {
        columns(py, &self.inner)
    }

    /// FloPy's `get_budget` selection: the table picked from (columns), the zone fields
    /// and the rows kept. Zones are field names; Python maps numbers to names first.
    #[pyo3(signature = (zone_names, names=None, zones=None, net=false))]
    fn select<'py>(
        &self,
        py: Python<'py>,
        zone_names: Vec<(i64, String)>,
        names: Option<Vec<String>>,
        zones: Option<Vec<String>>,
        net: bool,
    ) -> PyResult<(Columns<'py>, Vec<String>, Vec<bool>)> {
        let names: Option<Vec<&str>> = names
            .as_ref()
            .map(|n| n.iter().map(String::as_str).collect());
        let zones: Option<Vec<Zone>> = zones.map(|z| z.into_iter().map(Zone::Name).collect());
        let s = self
            .inner
            .selection(&zone_names, names.as_deref(), zones.as_deref(), net)
            .map_err(query_err)?;
        Ok((columns(py, &s.base)?, s.fields, s.keep))
    }
}
