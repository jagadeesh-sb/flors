"""Zone budget record arrays and tables in FloPy's layout (``flopy.utils.zonbud``): the
record array, the pivoted array, DataFrames and volumes. These follow FloPy 3.12.0's code
step by step, so dtypes, row order and values match it exactly."""

from datetime import timedelta

import numpy as np


def records(has_totim, zone_names, totim, time_step, stress_period, names, values):
    """FloPy's zone budget record array from the columns flors read."""
    dtype = [
        ("totim", float),
        ("time_step", int),
        ("stress_period", int),
        ("name", object),
    ] + [(z, float) for z in zone_names]
    if not has_totim:
        dtype.pop(0)
    out = np.zeros(len(names), dtype=dtype)
    if has_totim:
        out["totim"] = totim
    out["time_step"] = time_step
    out["stress_period"] = stress_period
    out["name"] = list(names)
    for i, z in enumerate(zone_names):
        out[z] = values[:, i]
    return out.view(type=np.recarray)


def pivot_recarray(recarray):
    """One row per (time step, zone), one column per budget term, as FloPy pivots."""
    dtype = [("totim", float), ("kper", int), ("kstp", int), ("zone", int)]
    record_names = np.unique(recarray["name"])
    for rec_name in record_names:
        dtype.append((rec_name, float))
    rnames = recarray.dtype.names
    zones = {i: int(i.split("_")[-1]) for i in rnames if i.startswith("ZONE")}
    kstp_kper = np.vstack(sorted({(rec["time_step"], rec["stress_period"]) for rec in recarray}))
    pvt_rec = np.recarray((1,), dtype=dtype)
    n = 0
    for kstp, kper in kstp_kper:
        idxs = np.asarray(
            (recarray["time_step"] == kstp) & (recarray["stress_period"] == kper)
        ).nonzero()
        if len(idxs) == 0:
            continue
        temp = recarray[idxs]
        for zonename, zone in zones.items():
            if n != 0:
                pvt_rec.resize((len(pvt_rec) + 1,), refcheck=False)
            pvt_rec["kstp"][-1] = kstp
            pvt_rec["kper"][-1] = kper
            pvt_rec["zone"][-1] = zone
            for rec in temp:
                pvt_rec[rec["name"]][-1] = rec[zonename]
            if "totim" in rnames:
                pvt_rec["totim"][-1] = temp["totim"][-1]
            else:
                pvt_rec["totim"][-1] = 0
            n += 1
    return pvt_rec


def totim_to_datetime(totim, start="1-1-1970", timeunit="D"):
    """Dates from simulation times, as FloPy's ``utils_def.totim_to_datetime``."""
    keys = {"S": ("seconds", 1.0), "M": ("minutes", 1.0), "H": ("hours", 1.0)}
    keys.update({"D": ("days", 1.0), "Y": ("days", 365.25)})
    if timeunit.upper() not in keys:
        # FloPy raises a bare Exception here, so callers catching it keep working.
        raise Exception(  # noqa: TRY002
            "'S'econds, 'M'inutes, 'H'ours, 'D'ays, 'Y'ears are the only timeunit "
            "values that can be passed to totim_to_datetime() function"
        )
    key, fact = keys[timeunit.upper()]
    return [start + timedelta(**{key: to * fact}) for to in totim]


_UNITS = {"SECONDS": "S", "MINUTES": "M", "HOURS": "H", "DAYS": "D", "YEARS": "Y"}


def recarray_to_dataframe(
    recarray,
    zonenamedict,
    start_datetime=None,
    timeunit="D",
    index_key="totim",
    zones=None,
    pivot=False,
):
    """A pandas DataFrame of a zone budget record array, as FloPy builds it."""
    import pandas as pd

    valid_index_keys = ["totim", "kstpkper"]
    assert index_key in valid_index_keys, f'index_key "{index_key}" is not valid.'
    valid_timeunit = ["S", "M", "H", "D", "Y"]
    timeunit = _UNITS.get(timeunit.upper(), timeunit)
    errmsg = f"Specified time units ({timeunit}) not recognized. Please use one of "
    assert timeunit in valid_timeunit, errmsg + ", ".join(valid_timeunit) + "."
    df = pd.DataFrame().from_records(recarray)
    if start_datetime is not None and "totim" in list(df):
        totim = totim_to_datetime(
            df.totim, start=pd.to_datetime(start_datetime), timeunit=timeunit
        )
        df["datetime"] = totim
        if pivot:
            return pd.DataFrame.from_records(recarray)
        index_cols = ["datetime", "name"]
    else:
        if pivot:
            return pd.DataFrame.from_records(recarray)
        if index_key == "totim" and "totim" in list(df):
            index_cols = ["totim", "name"]
        else:
            index_cols = ["time_step", "stress_period", "name"]
    df = df.set_index(index_cols)
    keep_cols = zones if zones is not None else zonenamedict.values()
    return df.loc[:, keep_cols]


def volumetric_flux(recarray, modeltime, extrapolate_kper=False):
    """Volumes from a pivoted zone budget, as FloPy's ``_volumetric_flux``."""
    import pandas as pd

    nper = len(modeltime.nstp)
    volumetric_data = {}
    zones = np.unique(recarray["zone"])
    for key in recarray.dtype.names:
        volumetric_data[key] = []
    if extrapolate_kper:
        volumetric_data.pop("kstp")
        perlen = modeltime.perlen
        totim = np.add.accumulate(perlen)
        for per in range(nper):
            idx = np.asarray(recarray["kper"] == per).nonzero()[0]
            if len(idx) == 0:
                continue
            temp = recarray[idx]
            for zone in zones:
                if zone == 0:
                    continue
                zix = np.asarray(temp["zone"] == zone).nonzero()[0]
                if len(zix) == 0:
                    raise Exception  # noqa: TRY002 (FloPy's exception type)
                for key in recarray.dtype.names:
                    if key == "totim":
                        volumetric_data[key].append(totim[per])
                    elif key == "tslen":
                        volumetric_data["perlen"].append(perlen[per])
                    elif key == "kstp":
                        continue
                    elif key == "kper":
                        volumetric_data[key].append(per)
                    elif key == "zone":
                        volumetric_data[key].append(zone)
                    else:
                        tmp = np.nanmean(temp[zix][key])
                        volumetric_data[key].append(tmp * perlen[per])
    else:
        n = 0
        tslen = {}
        dtotim = {}
        totim = modeltime.totim
        for ix, nstp in enumerate(modeltime.nstp):
            for stp in range(nstp):
                idx = np.asarray((recarray["kper"] == ix) & (recarray["kstp"] == stp)).nonzero()
                if len(idx[0]) == 0:
                    continue
                elif n == 0:
                    tslen[stp, ix] = totim[n]
                else:
                    tslen[stp, ix] = totim[n] - totim[n - 1]
                dtotim[stp, ix] = totim[n]
                n += 1
        ltslen = [tslen[rec["kstp"], rec["kper"]] for rec in recarray]
        if len(np.unique(recarray["totim"])) == 1:
            ltotim = [dtotim[rec["kstp"], rec["kper"]] for rec in recarray]
            recarray["totim"] = ltotim
        for name in recarray.dtype.names:
            if name in {"zone", "kstp", "kper", "tslen", "totim"}:
                volumetric_data[name] = recarray[name]
            else:
                volumetric_data[name] = recarray[name] * ltslen
    return pd.DataFrame.from_dict(volumetric_data)
