//! Unqualified OEM XML. CCSDS 502.0-B-2/B-3 §5, 505.0-B-3 §3 and the SANA
//! NDM/XML 4.0.0 common and OEM schemas determine order, cardinality and units.

use super::{MAX_XML_BYTES, XmlElement, XmlParser, child, number_value, optional_text, push_leaf, required_child, required_text};
use crate::FormatError;
use crate::ccsds::{ExtraField, MAX_OEM_SEGMENTS, MAX_STATE_VECTORS, MAX_TEXT, Oem, OemSegment, StateVector};
use crate::timecode::{TimeCodeError, TimeSystem, parse_ascii_time};
use stkcraft_time::Epoch;
use stkcraft_trace::{function_result, json};

const STATE_FIELDS: [&str; 10] = ["EPOCH", "X", "Y", "Z", "X_DOT", "Y_DOT", "Z_DOT", "X_DDOT", "Y_DDOT", "Z_DDOT"];
// Only these fixed labels may enter traces. Other frame names remain in the model.
const TRACE_FRAMES: [&str; 4] = ["ICRF", "GCRF", "EME2000", "J2000"];
const TRACE_CLOCKS: [&str; 5] = ["UTC", "TAI", "TT", "GPS", "TDB"];
const METADATA: [&str; 12] = [
    "COMMENT",
    "OBJECT_NAME",
    "OBJECT_ID",
    "CENTER_NAME",
    "REF_FRAME",
    "TIME_SYSTEM",
    "START_TIME",
    "USEABLE_START_TIME",
    "USEABLE_STOP_TIME",
    "STOP_TIME",
    "INTERPOLATION",
    "INTERPOLATION_DEGREE",
];

// The shared tokenizer accepts processing instructions, CDATA and comments for older profiles.
// This subset only admits the UTF-8 XML prologue and data, including CCSDS COMMENT elements.
fn document(text: &str) -> Result<XmlElement, FormatError> {
    let result = (|| {
        if text.len() > MAX_XML_BYTES {
            return Err(FormatError::TooLarge);
        }
        let invalid = || FormatError::Xml { path: "/".into(), message: "invalid XML character, declaration or markup".into() };
        let mut parser = XmlParser::new(text, true);
        if let Some(rest) = parser.text.strip_prefix("<?xml") {
            let (declaration, body) = rest.split_once("?>").ok_or_else(invalid)?;
            if !declaration.starts_with([' ', '\n', '\r', '\t']) || declaration.len() > 128 {
                return Err(invalid());
            }
            let mut tokens = declaration.split_ascii_whitespace();
            if !matches!(tokens.next(), Some("version=\"1.0\"" | "version='1.0'")) {
                return Err(invalid());
            }
            let mut next = tokens.next();
            if next
                .and_then(|item| item.strip_prefix("encoding="))
                .is_some_and(|value| value.eq_ignore_ascii_case("\"UTF-8\"") || value.eq_ignore_ascii_case("'UTF-8'"))
            {
                next = tokens.next();
            }
            if !matches!(next, None | Some("standalone=\"yes\"" | "standalone='yes'" | "standalone=\"no\"" | "standalone='no'"))
                || tokens.next().is_some()
            {
                return Err(invalid());
            }
            parser.position = parser.text.len() - body.len();
        }
        let body = parser.remaining();
        let invalid_char = |c: char| matches!(c, '\u{fffe}' | '\u{ffff}') || (c < ' ' && !matches!(c, '\t' | '\r' | '\n'));
        if body.contains("<!") || body.contains("<?") || body.contains("]]>") || parser.text.chars().any(invalid_char) {
            return Err(invalid());
        }
        // Numeric references must obey the same XML character rules as literal text.
        for tail in body.split("&#").skip(1) {
            let (reference, _) = tail.split_once(';').ok_or_else(invalid)?;
            let (digits, radix) = reference.strip_prefix('x').map_or((reference, 10), |digits| (digits, 16));
            if digits.starts_with('+') || u32::from_str_radix(digits, radix).ok().and_then(char::from_u32).is_none_or(invalid_char) {
                return Err(invalid());
            }
        }
        // The legacy tokenizer can include raw names or entity text in errors.
        // Keep the byte position for diagnostics without echoing untrusted data.
        parser
            .parse_document()
            .map_err(|_| FormatError::Xml { path: "/".into(), message: format!("malformed or unsupported OEM XML near byte {}", parser.position) })
    })();
    function_result("formats::ndm_xml::oem::document", || {
        json!({
            "input": {"bytes": text.len()}, "output": {"children": result.as_ref().ok().map(|root| root.children.len())},
            "error_class": result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

// Validate the entire tree before using first-child accessors. The required fields are
// read afterwards, so a missing optional element cannot mask a duplicate or change order.
fn check_shape(node: &XmlElement) -> Result<(), FormatError> {
    let result = (|| {
        let error = |message: &str| FormatError::Xml { path: node.path.clone(), message: message.into() };
        let name = node.name.as_str();
        let units = match name {
            "X" | "Y" | "Z" => Some("km"),
            "X_DOT" | "Y_DOT" | "Z_DOT" => Some("km/s"),
            "X_DDOT" | "Y_DDOT" | "Z_DDOT" => Some("km/s**2"),
            _ => None,
        };
        if name == "oem" {
            if node.attribute("id") != Some("CCSDS_OEM_VERS") || node.attributes.len() != 2 || node.attribute("version").is_none() {
                return Err(error("expected OEM id and version"));
            }
        } else if !node.attributes.is_empty() && (units.is_none() || node.attributes.len() != 1 || node.attribute("units") != units) {
            return Err(error("unexpected attribute or incompatible units"));
        }
        let fields: &[&str] = match name {
            "ndm" => &["COMMENT", "oem"],
            "oem" => &["header", "body"],
            "header" => &["COMMENT", "CLASSIFICATION", "CREATION_DATE", "ORIGINATOR", "MESSAGE_ID"],
            "body" => &["segment"],
            "segment" => &["metadata", "data"],
            "metadata" => &METADATA,
            "data" => &["COMMENT", "stateVector"],
            "stateVector" => &STATE_FIELDS,
            _ => {
                if !node.children.is_empty() {
                    return Err(error("unexpected child in OEM field"));
                }
                if name != "COMMENT" {
                    if node.text.len() > MAX_TEXT {
                        return Err(FormatError::Limit("OEM field too long"));
                    }
                    if node.text.trim().is_empty() || node.text.trim() != node.text.trim_ascii() || node.text.trim().chars().any(char::is_control) {
                        return Err(error("empty or multiline OEM field"));
                    }
                }
                return Ok(());
            }
        };
        if !node.text.trim_ascii().is_empty() {
            return Err(error("unexpected text in OEM container"));
        }
        let mut remaining = fields;
        for field in &node.children {
            let key = field.name.as_str();
            match key {
                "covarianceMatrix" => return Err(FormatError::Unsupported("OEM covariance")),
                "REF_FRAME_EPOCH" => return Err(FormatError::Unsupported("OEM reference frame epoch")),
                "MESSAGE_ID" if name == "ndm" => return Err(FormatError::Unsupported("NDM envelope message ID")),
                _ => {}
            }
            let index = remaining.iter().position(|&expected| expected == key).ok_or_else(|| error("duplicate, unexpected or out-of-order field"))?;
            let repeats = matches!(key, "COMMENT" | "segment" | "stateVector");
            remaining = remaining.get(index + usize::from(!repeats)..).unwrap_or_default();
            check_shape(field)?;
        }
        Ok(())
    })();
    function_result("formats::ndm_xml::oem::check_shape", || {
        json!({
            "input": {"attributes": node.attributes.len(), "children": node.children.len(), "bytes": node.text.len()},
            "output": {"valid": result.is_ok()}, "error_class": result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

fn read_segment(node: &XmlElement) -> Result<(OemSegment, Epoch, Epoch), FormatError> {
    let mut clock = None;
    let result = (|| {
        let meta = required_child(node, "metadata")?;
        let data = required_child(node, "data")?;
        let error = |message: &str| FormatError::Xml { path: node.path.clone(), message: message.into() };
        let time_system = required_text(meta, "TIME_SYSTEM")?;
        let system = TimeSystem::parse(&time_system).map_err(|reason| match reason {
            TimeCodeError::UnsupportedTimeSystem(_) => FormatError::Unsupported("OEM time system"),
            _ => error("unknown OEM time system"),
        })?;
        clock = Some(system.as_str());
        let epoch = |value: &str| parse_ascii_time(value, system).map_err(|_| error("invalid OEM epoch"));
        let start_time = required_text(meta, "START_TIME")?;
        let stop_time = required_text(meta, "STOP_TIME")?;
        let (start, stop) = (epoch(&start_time)?, epoch(&stop_time)?);
        let useable_start_time = optional_text(meta, "USEABLE_START_TIME")?;
        let useable_stop_time = optional_text(meta, "USEABLE_STOP_TIME")?;
        let interpolation = optional_text(meta, "INTERPOLATION")?;
        let interpolation_degree = optional_text(meta, "INTERPOLATION_DEGREE")?
            .map(|value| value.parse::<u32>().ok().filter(|n| (1..=64).contains(n)).ok_or_else(|| error("invalid interpolation degree")))
            .transpose()?;
        if interpolation.is_some() != interpolation_degree.is_some() {
            return Err(error("incomplete interpolation method and degree"));
        }
        let mut states = Vec::new();
        let mut accelerations = Vec::new();
        let mut first = None;
        let mut last = None;
        for vector in data.children.iter().filter(|c| c.name == "stateVector") {
            let label = required_text(vector, "EPOCH")?;
            let at = epoch(&label)?;
            if at < start || at > stop || last.is_some_and(|prev| at <= prev) {
                return Err(error("unordered epoch or epoch outside OEM span"));
            }
            first.get_or_insert(at);
            last = Some(at);
            let number = |key| {
                let element = required_child(vector, key)?;
                let value = number_value(element)?;
                // Parsing a nonzero value below the f64 subnormal range can silently yield zero.
                let mantissa = element.text.split_once(['e', 'E']).map_or(element.text.as_str(), |(m, _)| m);
                if value == 0.0 && mantissa.bytes().any(|digit| matches!(digit, b'1'..=b'9')) {
                    return Err(FormatError::Xml { path: element.path.clone(), message: "component underflow".into() });
                }
                Ok(value)
            };
            states.push(StateVector {
                epoch: label,
                position: [number("X")?, number("Y")?, number("Z")?],
                velocity: [number("X_DOT")?, number("Y_DOT")?, number("Z_DOT")?],
            });
            let acceleration = if ["X_DDOT", "Y_DDOT", "Z_DDOT"].iter().any(|key| child(vector, key).is_some()) {
                Some([number("X_DDOT")?, number("Y_DDOT")?, number("Z_DDOT")?])
            } else {
                None
            };
            accelerations.push(acceleration);
        }
        let (Some(first), Some(last)) = (first, last) else { return Err(error("empty OEM data")) };
        let from = useable_start_time.as_deref().map(epoch).transpose()?.unwrap_or(first);
        let to = useable_stop_time.as_deref().map(epoch).transpose()?.unwrap_or(last);
        if from < first || to > last || from > to {
            return Err(error("invalid useable span"));
        }
        let segment = OemSegment {
            object_name: required_text(meta, "OBJECT_NAME")?,
            object_id: Some(required_text(meta, "OBJECT_ID")?),
            center_name: required_text(meta, "CENTER_NAME")?,
            ref_frame: required_text(meta, "REF_FRAME")?,
            time_system,
            start_time,
            stop_time,
            interpolation,
            interpolation_degree,
            useable_start_time,
            useable_stop_time,
            states,
            accelerations,
            extra: Vec::new(),
        };
        Ok((segment, from, to))
    })();
    function_result("formats::ndm_xml::oem::read_segment", || {
        let segment = result.as_ref().ok().map(|(segment, _, _)| segment);
        json!({
            "input": {"source": "OEM_XML", "children": node.children.len(), "time_system": clock},
            "output": {
                "states": segment.map(|s| s.states.len()), "units": ["km", "km/s", "km/s**2"],
                "frame": segment.and_then(|s| TRACE_FRAMES.iter().find(|frame| frame.eq_ignore_ascii_case(&s.ref_frame))),
            },
            "error_class": result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

/// Parse a bare OEM 2.0/3.0 or one OEM in an unqualified NDM. COMMENT is informational
/// and omitted from the model. Version 3.0 header classification and message ID are retained.
/// Reject covariance, frame epochs, mixed objects/clocks and unsupported XML constructs.
/// Frame conversion and interpolation feasibility belong to crate::oem.
/// DEBUG records input size, state counts, whitelisted clock and first frame, or error class.
pub fn parse_oem_xml(text: &str) -> Result<Oem, FormatError> {
    let result = (|| {
        let root = document(text)?;
        if !matches!(root.name.as_str(), "oem" | "ndm") {
            return Err(FormatError::Xml { path: "/".into(), message: "expected ndm or oem".into() });
        }
        check_shape(&root)?;
        let payload = if root.name == "ndm" { required_child(&root, "oem")? } else { &root };
        let version = match payload.attribute("version") {
            Some(version @ ("2.0" | "3.0")) => version,
            _ => return Err(FormatError::Unsupported("OEM version")),
        };
        let header = required_child(payload, "header")?;
        let creation_date = required_text(header, "CREATION_DATE")?;
        parse_ascii_time(&creation_date, TimeSystem::Utc)
            .map_err(|_| FormatError::Xml { path: format!("{}/CREATION_DATE", header.path), message: "invalid UTC creation date".into() })?;
        let originator = required_text(header, "ORIGINATOR")?;
        let mut extra = Vec::new();
        for key in ["CLASSIFICATION", "MESSAGE_ID"] {
            if let Some(value) = optional_text(header, key)? {
                if version != "3.0" {
                    return Err(FormatError::Unsupported("3.0 header field in OEM 2.0"));
                }
                extra.push(ExtraField { key: key.into(), value });
            }
        }
        let body = required_child(payload, "body")?;
        required_child(body, "segment")?;
        if body.children.len() > MAX_OEM_SEGMENTS {
            return Err(FormatError::Limit("OEM segment limit exceeded"));
        }
        let mut segments: Vec<OemSegment> = Vec::new();
        let mut previous_stop = None;
        for node in &body.children {
            let (segment, start, stop) = read_segment(node)?;
            if let Some(first) = segments.first() {
                if first.object_name != segment.object_name
                    || first.object_id != segment.object_id
                    || !first.time_system.eq_ignore_ascii_case(&segment.time_system)
                {
                    return Err(FormatError::Xml { path: node.path.clone(), message: "mixed OEM objects or time systems".into() });
                }
            }
            if previous_stop.is_some_and(|previous| previous > start) {
                return Err(FormatError::Xml { path: node.path.clone(), message: "overlapping or unordered useable spans".into() });
            }
            previous_stop = Some(stop);
            segments.push(segment);
        }
        Ok(Oem { version: version.to_owned(), creation_date, originator, segments, extra })
    })();
    function_result("formats::ndm_xml::parse_oem_xml", || {
        let segments = result.as_ref().ok().map(|oem| &oem.segments);
        let first = segments.and_then(|segments| segments.first());
        json!({
            "input": {"bytes": text.len(), "source": "OEM_XML"},
            "output": {
                "segments": segments.map(Vec::len), "states": segments.map(|all| all.iter().map(|s| s.states.len()).sum::<usize>()),
                "units": ["km", "km/s", "km/s**2"],
                "time_system": first.and_then(|s| TRACE_CLOCKS.iter().find(|time| time.eq_ignore_ascii_case(&s.time_system))),
                "first_frame": first.and_then(|s| TRACE_FRAMES.iter().find(|frame| frame.eq_ignore_ascii_case(&s.ref_frame))),
            },
            "error_class": result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

/// Serialize a supported OEM to deterministic unqualified XML. Validate the resulting
/// representation before returning it so that unsupported fields and lossy writes fail.
/// DEBUG records bounded input counts and first frame/clock, output bytes or error class.
pub fn write_oem_xml(oem: &Oem) -> Result<String, FormatError> {
    let mut count = 0usize;
    let result = (|| {
        if !matches!(oem.version.as_str(), "2.0" | "3.0") {
            return Err(FormatError::Unsupported("OEM version"));
        }
        if oem.segments.len() > MAX_OEM_SEGMENTS {
            return Err(FormatError::Limit("OEM segment limit exceeded"));
        }
        if oem.extra.len() > 2 || oem.extra.iter().any(|field| !matches!(field.key.as_str(), "CLASSIFICATION" | "MESSAGE_ID")) {
            return Err(FormatError::Unsupported("OEM header field"));
        }
        let mut out =
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n  <oem id=\"CCSDS_OEM_VERS\" version=\"{}\">\n    <header>\n", oem.version);
        let field = |out: &mut String, indent, key, value: &str| {
            if value.len() > MAX_TEXT || out.len() > MAX_XML_BYTES {
                return Err(FormatError::Limit("OEM XML output limit exceeded"));
            }
            push_leaf(out, indent, key, value);
            Ok(())
        };
        if let Some(item) = oem.extra.iter().find(|item| item.key == "CLASSIFICATION") {
            field(&mut out, "      ", "CLASSIFICATION", &item.value)?;
        }
        field(&mut out, "      ", "CREATION_DATE", &oem.creation_date)?;
        field(&mut out, "      ", "ORIGINATOR", &oem.originator)?;
        if let Some(item) = oem.extra.iter().find(|item| item.key == "MESSAGE_ID") {
            field(&mut out, "      ", "MESSAGE_ID", &item.value)?;
        }
        out.push_str("    </header>\n    <body>\n");
        for segment in &oem.segments {
            if !segment.extra.is_empty() || segment.accelerations.len() != segment.states.len() {
                return Err(FormatError::Unsupported("OEM extra fields or unpaired accelerations"));
            }
            count = count.saturating_add(segment.states.len());
            if count > MAX_STATE_VECTORS {
                return Err(FormatError::Limit("OEM state vector limit exceeded"));
            }
            out.push_str("      <segment>\n        <metadata>\n");
            let id = segment.object_id.as_deref().ok_or(FormatError::Missing("OBJECT_ID"))?;
            let degree = segment.interpolation_degree.map(|n| n.to_string());
            for (key, value) in [
                ("OBJECT_NAME", Some(segment.object_name.as_str())),
                ("OBJECT_ID", Some(id)),
                ("CENTER_NAME", Some(segment.center_name.as_str())),
                ("REF_FRAME", Some(segment.ref_frame.as_str())),
                ("TIME_SYSTEM", Some(segment.time_system.as_str())),
                ("START_TIME", Some(segment.start_time.as_str())),
                ("USEABLE_START_TIME", segment.useable_start_time.as_deref()),
                ("USEABLE_STOP_TIME", segment.useable_stop_time.as_deref()),
                ("STOP_TIME", Some(segment.stop_time.as_str())),
                ("INTERPOLATION", segment.interpolation.as_deref()),
                ("INTERPOLATION_DEGREE", degree.as_deref()),
            ] {
                if let Some(value) = value {
                    field(&mut out, "          ", key, value)?;
                }
            }
            out.push_str("        </metadata>\n        <data>\n");
            for (state, acceleration) in segment.states.iter().zip(&segment.accelerations) {
                out.push_str("          <stateVector>\n");
                field(&mut out, "            ", "EPOCH", &state.epoch)?;
                let values = state.position.iter().chain(&state.velocity).chain(acceleration.iter().flatten());
                for (name, value) in STATE_FIELDS.iter().skip(1).zip(values) {
                    let units = if name.ends_with("_DDOT") {
                        "km/s**2"
                    } else if name.ends_with("_DOT") {
                        "km/s"
                    } else {
                        "km"
                    };
                    out.push_str(&format!("            <{name} units=\"{units}\">{value}</{name}>\n"));
                }
                out.push_str("          </stateVector>\n");
            }
            out.push_str("        </data>\n      </segment>\n");
        }
        out.push_str("    </body>\n  </oem>\n</ndm>\n");
        if parse_oem_xml(&out)? != *oem {
            return Err(FormatError::Unsupported("lossy OEM XML representation"));
        }
        Ok(out)
    })();
    function_result("formats::ndm_xml::write_oem_xml", || {
        let first = oem.segments.first();
        json!({
            "input": {
                "source": "OEM", "segments": oem.segments.len(), "states_checked": count, "units": ["km", "km/s", "km/s**2"],
                "first_time_system": first.and_then(|s| TRACE_CLOCKS.iter().find(|time| time.eq_ignore_ascii_case(&s.time_system))),
                "first_frame": first.and_then(|s| TRACE_FRAMES.iter().find(|frame| frame.eq_ignore_ascii_case(&s.ref_frame))),
            },
            "output": {"bytes": result.as_ref().ok().map(String::len)}, "error_class": result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

#[cfg(test)]
mod tests;
