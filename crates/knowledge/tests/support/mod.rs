//! Shared metadata for the knowledge pack and its manifest tests.
use stkcraft_knowledge::FormulaInfo;

pub(super) fn formulas() -> Vec<FormulaInfo> {
    vec![
        FormulaInfo::public("time.scale.tai", "TAI scale", "time", "IERS Conventions 2010, ch. 2"),
        FormulaInfo::public("time.leap.taiMinusUtc", "TAI-UTC offset", "time", "IERS Bulletin C"),
        FormulaInfo::public("frames.precession.iau2006", "IAU 2006 precession", "frames", "Capitaine 2003"),
        FormulaInfo::public("frames.precession.angles", "P03 angles", "frames", "Capitaine et al. 2003, eq. 40"),
        FormulaInfo::public("frames.obliquity.iau2006", "P03 obliquity", "frames", "Capitaine et al. 2003, eq. 39"),
        FormulaInfo::public("frames.equinoxes.principal", "Classical projection", "frames", "IERS Conventions 2010, ch. 5"),
        FormulaInfo::public("frames.bias.j2000", "Frame bias", "frames", "IERS Conventions 2010, sec. 5.4.4"),
        FormulaInfo::public("frames.geodetic.inverse", "WGS84 inverse", "frames", "EPSG method 9602"),
        FormulaInfo::public("frames.cio.iers2010", "Celestial to terrestrial orientation via the CIO", "frames", "IERS Conventions 2010, ch. 5"),
        FormulaInfo::public("frames.geodetic.motion", "WGS84 rates and heading", "frames", "EPSG method 9602"),
        FormulaInfo::public("frames.geodetic.wgs84", "WGS84 geodetic", "frames", "NIMA TR8350.2"),
        FormulaInfo::public("frames.geodetic.spheroid", "Body-fixed site", "frames", "NAIF GEOREC"),
        FormulaInfo::public("orbit.twobody.mean", "Epoch mean anomaly", "orbit", "Vallado 2013"),
        FormulaInfo::public("orbit.twobody.elements", "Classical element state", "orbit", "Vallado 2013"),
        FormulaInfo::public("frames.rotation.perifocal", "Perifocal rotation", "frames", "Vallado 2013"),
        FormulaInfo::public("orbit.twobody.kepler", "Kepler equation", "orbit", "Vallado 2013"),
        FormulaInfo::public("orbit.j2.secular", "J2 secular drift", "orbit", "Vallado 2013"),
        FormulaInfo::public("orbit.sgp4.initl", "SGP4 INITL", "orbit", "Hoots & Roehrich 1980"),
        FormulaInfo::public("orbit.forces.j2j4", "J2-J4 acceleration", "orbit", "Montenbruck & Gill 2000"),
        FormulaInfo::public("access.visibility.lineOfSight", "Line of sight", "access", "Derived"),
        FormulaInfo::public("access.aer.localHorizontal", "Geometric AER", "access", "ESA Navipedia, ECEF and ENU, eqs. 6-11"),
        FormulaInfo::public("access.interval.accumulate", "Disjoint interval sum", "access", "Derived"),
        FormulaInfo::public("access.window.duration", "Access duration", "access", "Derived"),
        FormulaInfo::public("access.event.bracket", "Detected crossing radius", "access", "Derived"),
        FormulaInfo::public("access.range.rate", "Signed range rate", "access", "Derived"),
        FormulaInfo::public("access.aer.localRates", "Geometric AER rates", "access", "Derivative of ESA Navipedia, ECEF and ENU, eqs. 6-11"),
        FormulaInfo::public("sensor.fov.conic", "Conic FOV", "sensor", "Derived"),
        FormulaInfo::public("sensor.fov.rectangular", "Rectangular FOV", "sensor", "Derived"),
        FormulaInfo::public("sensor.pointing.nadir", "Geocentric nadir", "sensor", "Derived"),
    ]
}
