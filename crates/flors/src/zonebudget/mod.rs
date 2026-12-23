//! Zone budgets with MODFLOW 6's zbud6 program, as FloPy 3.12.0's `ZoneBudget6`: write
//! the zone file and the zbud6 name file, run zbud6, and read its CSV output into FloPy's
//! zone budget table.
mod direct;
mod model;
mod paths;
mod select;
mod table;
mod zonefile;

pub use direct::{compute, ZoneBudgetRun, ZoneRow};
pub use paths::relpath;
pub use select::{ZbSelection, Zone};
pub use table::{ZbRecord, ZoneBudgetTable};
pub use zonefile::ZoneFile6;

use crate::output::{CellBudgetFile, GrbFile};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The three files a zbud6 name file can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZbFile {
    /// The zone file (ZON).
    Zon,
    /// The cell-by-cell budget file (BUD).
    Bud,
    /// The binary grid file (GRB).
    Grb,
}

impl ZbFile {
    /// FloPy's package abbreviations, any case; `cbc` is taken as `bud`.
    pub fn parse(name: &str) -> io::Result<Self> {
        match name.to_ascii_lowercase().as_str() {
            "zon" => Ok(ZbFile::Zon),
            "bud" | "cbc" => Ok(ZbFile::Bud),
            "grb" => Ok(ZbFile::Grb),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{other} package is not valid for zonebudget"),
            )),
        }
    }

    fn word(self) -> &'static str {
        match self {
            ZbFile::Zon => "ZON",
            ZbFile::Bud => "BUD",
            ZbFile::Grb => "GRB",
        }
    }
}

/// A zbud6 run: its name, folder, program, and the files its name file names.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBudget6 {
    /// Name of the zbud6 files: `<name>.zbnam`, `<name>.zon`, `<name>.csv`.
    pub name: String,
    /// Folder the zbud6 files are written to and zbud6 runs in.
    pub model_ws: PathBuf,
    /// The zbud6 program: a path, or a name found on PATH.
    pub exe_name: String,
    /// Name file extension, `.zbnam` by default.
    pub extension: String,
    /// The zones.
    pub zon: Option<ZoneFile6>,
    /// The budget file, as given or joined to `model_ws` when it is there.
    pub bud: Option<PathBuf>,
    /// The binary grid file, the same way.
    pub grb: Option<PathBuf>,
    order: Vec<ZbFile>,
    table: Option<ZoneBudgetTable>,
}

impl ZoneBudget6 {
    /// FloPy's `ZoneBudget6(name, model_ws, exe_name, extension)`; FloPy's defaults are
    /// `"zonebud"`, `"."`, `"zbud6"` and `".zbnam"`.
    pub fn new(name: &str, model_ws: impl Into<PathBuf>, exe_name: &str, extension: &str) -> Self {
        let extension = match extension.starts_with('.') {
            true => extension.to_string(),
            false => format!(".{extension}"),
        };
        ZoneBudget6 {
            name: name.into(),
            model_ws: model_ws.into(),
            exe_name: exe_name.into(),
            extension,
            zon: None,
            bud: None,
            grb: None,
            order: Vec::new(),
            table: None,
        }
    }

    fn mark(&mut self, f: ZbFile) {
        if !self.order.contains(&f) {
            self.order.push(f);
        }
    }

    /// Use `zones`; its file is named `<name><extension>`, as FloPy's `ZoneFile6` names it.
    pub fn add_zone_file(&mut self, mut zones: ZoneFile6) {
        zones.filename = format!("{}{}", self.name, zones.extension);
        self.zon = Some(zones);
        self.mark(ZbFile::Zon);
    }

    /// FloPy's `add_package` for a budget or grid file name. A name found in `model_ws` is
    /// joined to it; otherwise it is used as given. The file must exist, as FloPy opens it.
    /// Reading a zone file from disk is not built yet.
    pub fn add_package(&mut self, kind: &str, file: impl AsRef<Path>) -> io::Result<()> {
        let kind = ZbFile::parse(kind)?;
        let given = file.as_ref();
        let in_ws = self.model_ws.join(given);
        let path = if in_ws.exists() {
            in_ws
        } else {
            given.to_path_buf()
        };
        if kind == ZbFile::Zon {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "loading a zone file is not built yet; use add_zone_file",
            ));
        }
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no file {}", path.display()),
            ));
        }
        self.set_file(kind, path)
    }

    /// Name a budget or grid file as it is, without looking for it in `model_ws`.
    pub fn set_file(&mut self, kind: ZbFile, path: impl Into<PathBuf>) -> io::Result<()> {
        match kind {
            ZbFile::Bud => self.bud = Some(path.into()),
            ZbFile::Grb => self.grb = Some(path.into()),
            ZbFile::Zon => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "a zone file is set with add_zone_file",
                ))
            }
        }
        self.mark(kind);
        Ok(())
    }

    /// Write zone files to another folder from now on.
    pub fn change_model_ws(&mut self, model_ws: impl Into<PathBuf>) {
        self.model_ws = model_ws.into();
    }

    /// Rename the zbud6 files; the zone file keeps its extension.
    pub fn change_model_name(&mut self, name: &str) {
        self.name = name.into();
        if let Some(z) = &mut self.zon {
            let ext = z.filename.rsplit('.').next().unwrap_or("").to_string();
            z.filename = format!("{name}.{ext}");
        }
    }

    /// The name file text: one line per file, in the order they were added.
    pub fn name_file_text(&self) -> io::Result<String> {
        let mut s = String::from("BEGIN ZONEBUDGET\n");
        for &f in &self.order {
            let path = match f {
                ZbFile::Zon => self.zon.as_ref().map(|z| z.filename.clone()),
                ZbFile::Bud => self
                    .bud
                    .as_deref()
                    .map(|p| relpath(p, &self.model_ws))
                    .transpose()?,
                ZbFile::Grb => self
                    .grb
                    .as_deref()
                    .map(|p| relpath(p, &self.model_ws))
                    .transpose()?,
            };
            if let Some(p) = path {
                s.push_str(&format!("  {}   {p}\n", f.word()));
            }
        }
        s.push_str("END ZONEBUDGET\n");
        Ok(s)
    }

    /// The name file's path.
    pub fn name_file(&self) -> PathBuf {
        self.model_ws
            .join(format!("{}{}", self.name, self.extension))
    }

    /// FloPy's `write_input`: the zone file, then the name file, in `model_ws`.
    pub fn write_input(&self, line_length: usize) -> io::Result<()> {
        if let Some(z) = &self.zon {
            std::fs::write(self.model_ws.join(&z.filename), z.render(line_length)?)?;
        }
        std::fs::write(self.name_file(), self.name_file_text()?)
    }

    /// FloPy's `run_model`: run zbud6 on the name file in `model_ws`. Returns whether
    /// zbud6 printed "normal termination", and its output lines (FloPy returns an empty
    /// list, as it does not ask for them).
    pub fn run_model(
        &self,
        exe_name: Option<&str>,
        nam_file: Option<&str>,
        silent: bool,
    ) -> io::Result<(bool, Vec<String>)> {
        let exe = exe_name.unwrap_or(&self.exe_name);
        let nam = nam_file.map_or(format!("{}{}", self.name, self.extension), str::to_string);
        if !self.model_ws.join(&nam).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("The namefile for this model does not exist: {nam}"),
            ));
        }
        let arg = Path::new(&nam).file_name().unwrap_or_default();
        // A relative path names a program from the caller's folder, as in FloPy; left
        // relative, Linux would look for it from `model_ws`, where zbud6 runs.
        let exe = match Path::new(exe) {
            p if p.is_relative() && p.components().count() > 1 => std::env::current_dir()?.join(p),
            p => p.to_path_buf(),
        };
        let out = Command::new(exe)
            .arg(arg)
            .current_dir(&self.model_ws)
            .stdin(Stdio::null())
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        if !silent {
            lines.iter().for_each(|l| println!("{l}"));
        }
        let ok = lines
            .iter()
            .any(|l| l.to_lowercase().contains("normal termination"));
        Ok((ok, lines))
    }

    /// The CSV zbud6 wrote for this name, `<model_ws>/<name>.csv`.
    pub fn csv_file(&self) -> PathBuf {
        self.model_ws.join(format!("{}.csv", self.name))
    }

    fn zones(&self) -> io::Result<&ZoneFile6> {
        self.zon.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "the zone budget has no zone file")
        })
    }

    /// FloPy's `get_budget(f, names, zones, net)`: read zbud6's CSV (`f`, else this
    /// name's CSV, read once and kept), then pick terms and zones. `pivot` is not built
    /// yet in Rust; the Python package has it.
    pub fn get_budget(
        &mut self,
        f: Option<&Path>,
        names: Option<&[&str]>,
        zones: Option<&[Zone]>,
        net: bool,
    ) -> io::Result<ZoneBudgetTable> {
        let aliases = self.zones()?.aliases.clone();
        if f.is_some() || self.table.is_none() {
            let path = f.map_or_else(|| self.csv_file(), Path::to_path_buf);
            self.table = Some(ZoneBudgetTable::read_csv(path, &aliases)?);
        }
        let names_of_zones = self.zones()?.zone_names();
        let table = self.table.as_ref().expect("read above");
        table.select(&names_of_zones, names, zones, net)
    }

    /// The zone budget computed by flors from the budget and grid files, without zbud6:
    /// the numbers zbud6 writes to its CSV file.
    pub fn compute_budget(&self) -> io::Result<ZoneBudgetRun> {
        let zon = self.zones()?;
        let bud = self.bud.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "the zone budget has no budget file",
            )
        })?;
        let cbc = CellBudgetFile::open(bud)?;
        let grb = self.grb.as_ref().map(GrbFile::open).transpose()?;
        compute(&cbc, grb.as_ref(), &zon.izone)
    }
}
