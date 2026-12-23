//! FloPy's `model.output.zonebudget(izone)`: a zone budget set up on a model's own files.
use super::{ZoneBudget6, ZoneFile6};
use crate::sim::ModelOutput;
use std::io;

impl ModelOutput {
    /// A `ZoneBudget6` named `zonebud` in the simulation folder, with zones `izone` (C
    /// order of `shape`), the model's budget file and, for GWF and GWT models, its binary
    /// grid file. None when the model saves no budget file or it will not open, as FloPy
    /// returns None then. A model without OC has no such method in FloPy; here it is an
    /// error.
    pub fn zonebudget(
        &self,
        izone: Vec<i64>,
        shape: Vec<usize>,
    ) -> io::Result<Option<ZoneBudget6>> {
        if !self.oc {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "zonebudget() needs an OC package, as in FloPy",
            ));
        }
        let Some(bud) = self.budget.as_ref().map(|b| self.ws.join(b)) else {
            return Ok(None);
        };
        if std::fs::File::open(&bud).is_err() {
            return Ok(None);
        }
        let mut zb = ZoneBudget6::new("zonebud", &self.ws, "zbud6", ".zbnam");
        zb.add_zone_file(ZoneFile6::new(izone, shape)?);
        zb.add_package("bud", bud)?;
        if let Some(g) = &self.grb {
            zb.add_package("grb", self.ws.join(g))?;
        }
        Ok(Some(zb))
    }
}
