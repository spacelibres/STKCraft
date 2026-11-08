//! Strict, dependency-free NDM/XML (OPM/OMM subset).
//!
//! The parser is hand-written: no external XML crate, no DTD/DOCTYPE, no custom entities. It
//! bounds message size, element count, nesting depth and text size, decodes only the five XML
//! entities plus numeric character references, and reports element paths on every error.
//!
//! Unknown-element policy: structural and leaf elements outside the documented OPM/OMM subset are
//! rejected with their element path. COMMENT elements are ignored. Optional standard elements that
//! are not part of the core model (MEAN_ELEMENT_THEORY, REF_FRAME_EPOCH, COV_REF_FRAME) are
//! accepted and ignored. Writers emit a deterministic, indented document with fixed element order.

use std::collections::BTreeMap;

use crate::FormatError;
use crate::ccsds::{Covariance, MAX_VALUE, Omm, Opm, StateVector, covariance_key, covariance_name};

pub const MAX_XML_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_XML_DEPTH: usize = 64;
pub const MAX_XML_ELEMENTS: usize = 100_000;
pub const MAX_XML_TEXT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
struct XmlElement {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<XmlElement>,
    text: String,
    path: String,
}

impl XmlElement {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }
}

struct XmlParser<'a> {
    text: &'a str,
    position: usize,
    elements: usize,
}

impl<'a> XmlParser<'a> {
    fn new(text: &'a str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Self { text, position: 0, elements: 0 }
    }

    fn remaining(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn starts_with(&self, needle: &str) -> bool {
        self.remaining().starts_with(needle)
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.remaining().chars().next() {
            if character.is_whitespace() {
                self.position += character.len_utf8();
            } else {
                break;
            }
        }
    }

    fn error(&self, path: &str, message: impl Into<String>) -> FormatError {
        FormatError::Xml { path: path.to_string(), message: message.into() }
    }

    fn skip_comment(&mut self, path: &str) -> Result<(), FormatError> {
        let Some(end) = self.remaining().find("-->") else {
            return Err(self.error(path, "unterminated XML comment"));
        };
        self.position += end + 3;
        Ok(())
    }

    fn skip_processing_instruction(&mut self, path: &str) -> Result<(), FormatError> {
        let Some(end) = self.remaining().find("?>") else {
            return Err(self.error(path, "unterminated processing instruction"));
        };
        self.position += end + 2;
        Ok(())
    }

    fn skip_misc(&mut self, path: &str) -> Result<(), FormatError> {
        loop {
            self.skip_whitespace();
            if self.starts_with("<!--") {
                self.skip_comment(path)?;
            } else if self.starts_with("<?") {
                self.skip_processing_instruction(path)?;
            } else if self.starts_with("<!") {
                return Err(self.error(path, "DOCTYPE/declarations are not allowed"));
            } else {
                return Ok(());
            }
        }
    }

    fn read_name(&mut self, path: &str) -> Result<String, FormatError> {
        let start = self.position;
        while let Some(character) = self.remaining().chars().next() {
            let allowed = character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.' | ':');
            if !allowed {
                break;
            }
            self.position += character.len_utf8();
        }
        if self.position == start {
            return Err(self.error(path, "expected an element or attribute name"));
        }
        let raw = self.text.get(start..self.position).ok_or_else(|| self.error(path, "invalid name boundary"))?;
        Ok(local_name(raw))
    }

    fn decode_entities(&self, raw: &str, path: &str) -> Result<String, FormatError> {
        if !raw.contains('&') {
            return Ok(raw.to_string());
        }
        let mut decoded = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(index) = rest.find('&') {
            decoded.push_str(rest.get(..index).unwrap_or_default());
            let tail = rest.get(index + 1..).unwrap_or_default();
            let Some(end) = tail.find(';') else {
                return Err(self.error(path, "unterminated entity reference"));
            };
            let entity = tail.get(..end).unwrap_or_default();
            let value = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    let number = u32::from_str_radix(entity.get(2..).unwrap_or_default(), 16)
                        .map_err(|_| self.error(path, format!("invalid character reference &{entity};")))?;
                    char::from_u32(number).ok_or_else(|| self.error(path, "invalid character reference"))?
                }
                _ if entity.starts_with('#') => {
                    let number = entity
                        .get(1..)
                        .unwrap_or_default()
                        .parse::<u32>()
                        .map_err(|_| self.error(path, format!("invalid character reference &{entity};")))?;
                    char::from_u32(number).ok_or_else(|| self.error(path, "invalid character reference"))?
                }
                _ => return Err(self.error(path, format!("unknown entity &{entity};"))),
            };
            if value == '\0' {
                return Err(self.error(path, "NUL character is not allowed"));
            }
            decoded.push(value);
            if decoded.len() > MAX_XML_TEXT_BYTES {
                return Err(self.error(path, "decoded text exceeds the size limit"));
            }
            rest = tail.get(end + 1..).unwrap_or_default();
        }
        decoded.push_str(rest);
        if decoded.len() > MAX_XML_TEXT_BYTES {
            return Err(self.error(path, "decoded text exceeds the size limit"));
        }
        Ok(decoded)
    }

    fn parse_element(&mut self, parent_path: &str, depth: usize) -> Result<XmlElement, FormatError> {
        if depth > MAX_XML_DEPTH {
            return Err(self.error(parent_path, format!("nesting depth exceeds {MAX_XML_DEPTH}")));
        }
        if !self.starts_with("<") {
            return Err(self.error(parent_path, "expected '<'"));
        }
        self.position += 1;
        if self.starts_with("/") {
            return Err(self.error(parent_path, "unexpected closing tag"));
        }
        let name = self.read_name(parent_path)?;
        let path = if parent_path == "/" { format!("/{name}") } else { format!("{parent_path}/{name}") };
        self.elements += 1;
        if self.elements > MAX_XML_ELEMENTS {
            return Err(self.error(&path, format!("element count exceeds {MAX_XML_ELEMENTS}")));
        }
        let mut attributes = BTreeMap::new();
        loop {
            self.skip_whitespace();
            if self.starts_with("/>") {
                self.position += 2;
                return Ok(XmlElement { name, attributes, children: Vec::new(), text: String::new(), path });
            }
            if self.starts_with(">") {
                self.position += 1;
                break;
            }
            let attribute_name = self.read_name(&path)?;
            self.skip_whitespace();
            if !self.starts_with("=") {
                return Err(self.error(&path, format!("attribute {attribute_name} has no '='")));
            }
            self.position += 1;
            self.skip_whitespace();
            let quote = if self.starts_with("\"") {
                '"'
            } else if self.starts_with("'") {
                '\''
            } else {
                return Err(self.error(&path, format!("attribute {attribute_name} is not quoted")));
            };
            self.position += quote.len_utf8();
            let value_start = self.position;
            let Some(end) = self.remaining().find(quote) else {
                return Err(self.error(&path, format!("unterminated attribute {attribute_name}")));
            };
            let raw = self.text.get(value_start..value_start + end).ok_or_else(|| self.error(&path, "invalid attribute boundary"))?;
            if raw.len() > MAX_XML_TEXT_BYTES {
                return Err(self.error(&path, "attribute value exceeds the size limit"));
            }
            let value = self.decode_entities(raw, &path)?;
            if attributes.insert(attribute_name.clone(), value).is_some() {
                return Err(self.error(&path, format!("duplicate attribute {attribute_name}")));
            }
            self.position += end + quote.len_utf8();
        }
        let mut children = Vec::new();
        let mut text = String::new();
        loop {
            if self.position >= self.text.len() {
                return Err(self.error(&path, format!("element {name} is not closed")));
            }
            if self.starts_with("</") {
                self.position += 2;
                let closing = self.read_name(&path)?;
                if closing != name {
                    return Err(self.error(&path, format!("closing tag {closing} does not match {name}")));
                }
                self.skip_whitespace();
                if !self.starts_with(">") {
                    return Err(self.error(&path, "expected '>' after closing tag"));
                }
                self.position += 1;
                return Ok(XmlElement { name, attributes, children, text, path });
            }
            if self.starts_with("<!--") {
                self.skip_comment(&path)?;
                continue;
            }
            if self.starts_with("<![CDATA[") {
                self.position += 9;
                let Some(end) = self.remaining().find("]]>") else {
                    return Err(self.error(&path, "unterminated CDATA section"));
                };
                let raw = self.remaining().get(..end).ok_or_else(|| self.error(&path, "invalid CDATA boundary"))?;
                text.push_str(raw);
                if text.len() > MAX_XML_TEXT_BYTES {
                    return Err(self.error(&path, "text exceeds the size limit"));
                }
                self.position += end + 3;
                continue;
            }
            if self.starts_with("<?") {
                self.skip_processing_instruction(&path)?;
                continue;
            }
            if self.starts_with("<!") {
                return Err(self.error(&path, "DOCTYPE/declarations are not allowed"));
            }
            if self.starts_with("<") {
                children.push(self.parse_element(&path, depth + 1)?);
                continue;
            }
            let Some(end) = self.remaining().find('<') else {
                return Err(self.error(&path, format!("element {name} is not closed")));
            };
            let raw = self.remaining().get(..end).ok_or_else(|| self.error(&path, "invalid text boundary"))?;
            let decoded = self.decode_entities(raw, &path)?;
            text.push_str(&decoded);
            if text.len() > MAX_XML_TEXT_BYTES {
                return Err(self.error(&path, "text exceeds the size limit"));
            }
            self.position += end;
        }
    }

    fn parse_document(&mut self) -> Result<XmlElement, FormatError> {
        self.skip_misc("/")?;
        if self.position >= self.text.len() {
            return Err(self.error("/", "empty XML document"));
        }
        let root = self.parse_element("/", 0)?;
        self.skip_misc(&root.path)?;
        if self.position != self.text.len() {
            return Err(self.error(&root.path, "trailing content after the root element"));
        }
        Ok(root)
    }
}

fn local_name(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_ascii_uppercase()
}

fn parse_document(text: &str) -> Result<XmlElement, FormatError> {
    if text.len() > MAX_XML_BYTES {
        return Err(FormatError::TooLarge);
    }
    XmlParser::new(text).parse_document()
}

fn check_container(element: &XmlElement, allowed: &[&str]) -> Result<(), FormatError> {
    if !element.text.trim().is_empty() {
        return Err(FormatError::Xml { path: element.path.clone(), message: "unexpected text in a container element".to_string() });
    }
    for child in &element.children {
        if child.name == "COMMENT" {
            continue;
        }
        if !allowed.contains(&child.name.as_str()) {
            return Err(FormatError::Xml { path: child.path.clone(), message: "unexpected element in this NDM subset".to_string() });
        }
    }
    Ok(())
}

fn child<'a>(element: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    element.children.iter().find(|child| child.name == name)
}

fn required_child<'a>(element: &'a XmlElement, name: &str) -> Result<&'a XmlElement, FormatError> {
    child(element, name).ok_or_else(|| FormatError::Xml { path: format!("{}/{name}", element.path), message: "missing required element".to_string() })
}

fn leaf_text(element: &XmlElement) -> Result<String, FormatError> {
    if let Some(child) = element.children.iter().find(|child| child.name != "COMMENT") {
        return Err(FormatError::Xml { path: child.path.clone(), message: "unexpected child element".to_string() });
    }
    let text = element.text.trim();
    if text.is_empty() {
        return Err(FormatError::Xml { path: element.path.clone(), message: "element has no text".to_string() });
    }
    Ok(text.to_string())
}

fn required_text(parent: &XmlElement, name: &str) -> Result<String, FormatError> {
    leaf_text(required_child(parent, name)?)
}

fn optional_text(parent: &XmlElement, name: &str) -> Result<Option<String>, FormatError> {
    match child(parent, name) {
        Some(element) => Ok(Some(leaf_text(element)?)),
        None => Ok(None),
    }
}

fn number_value(element: &XmlElement) -> Result<f64, FormatError> {
    let text = leaf_text(element)?;
    let value = text.parse::<f64>().map_err(|_| FormatError::Xml { path: element.path.clone(), message: "expected a number".to_string() })?;
    if !value.is_finite() || value.abs() > MAX_VALUE {
        return Err(FormatError::Xml { path: element.path.clone(), message: "number is non-finite or out of range".to_string() });
    }
    Ok(value)
}

fn required_number(parent: &XmlElement, name: &str) -> Result<f64, FormatError> {
    number_value(required_child(parent, name)?)
}

fn optional_number(parent: &XmlElement, name: &str) -> Result<Option<f64>, FormatError> {
    match child(parent, name) {
        Some(element) => Ok(Some(number_value(element)?)),
        None => Ok(None),
    }
}

fn root_payload(root: &XmlElement) -> Result<(&XmlElement, &'static str), FormatError> {
    if root.name == "NDM" {
        check_container(root, &["OPM", "OMM"])?;
        let mut payload = None;
        let mut kind = "";
        for child in &root.children {
            if child.name == "COMMENT" {
                continue;
            }
            if child.name == "OPM" || child.name == "OMM" {
                if payload.is_some() {
                    return Err(FormatError::Xml { path: root.path.clone(), message: "expected exactly one OPM or OMM payload".to_string() });
                }
                payload = Some(child);
                kind = if child.name == "OPM" { "OPM" } else { "OMM" };
            }
        }
        let payload = payload.ok_or_else(|| FormatError::Xml { path: root.path.clone(), message: "missing OPM or OMM payload".to_string() })?;
        Ok((payload, kind))
    } else if root.name == "OPM" || root.name == "OMM" {
        Ok((root, if root.name == "OPM" { "OPM" } else { "OMM" }))
    } else {
        Err(FormatError::Xml { path: root.path.clone(), message: "unsupported NDM/XML root element".to_string() })
    }
}

fn version_value(root: &XmlElement, payload: &XmlElement, kind: &str) -> Result<String, FormatError> {
    payload
        .attribute("VERSION")
        .or_else(|| root.attribute("VERSION"))
        .map(str::to_string)
        .ok_or_else(|| FormatError::Xml { path: payload.path.clone(), message: format!("{kind} is missing the version attribute") })
}

fn covariance_matrix(element: &XmlElement) -> Result<Covariance, FormatError> {
    let allowed: Vec<&str> = std::iter::once("COV_REF_FRAME")
        .chain(std::iter::once("COMMENT"))
        .chain((0..6).flat_map(|row| (0..=row).map(move |column| covariance_name(row, column))))
        .collect();
    check_container(element, &allowed)?;
    let mut covariance = Covariance::zero();
    for child in &element.children {
        if child.name == "COMMENT" || child.name == "COV_REF_FRAME" {
            continue;
        }
        let (row, column) = covariance_key(&child.name)
            .ok_or_else(|| FormatError::Xml { path: child.path.clone(), message: "unknown covariance element".to_string() })?;
        covariance.matrix[row][column] = number_value(child)?;
    }
    for row in 0..6 {
        for column in 0..row {
            covariance.matrix[column][row] = covariance.matrix[row][column];
        }
    }
    Ok(covariance)
}

pub fn parse_opm_xml(text: &str) -> Result<Opm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "OPM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected an OPM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let segment = required_child(body, "SEGMENT")?;
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(metadata, &["OBJECT_NAME", "OBJECT_ID", "CENTER_NAME", "REF_FRAME", "TIME_SYSTEM", "EPOCH", "REF_FRAME_EPOCH"])?;
    let object_name = required_text(metadata, "OBJECT_NAME")?;
    let object_id = optional_text(metadata, "OBJECT_ID")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame = required_text(metadata, "REF_FRAME")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let data = required_child(segment, "DATA")?;
    check_container(data, &["STATEVECTOR", "COVARIANCEMATRIX"])?;
    let state_vector = required_child(data, "STATEVECTOR")?;
    check_container(state_vector, &["EPOCH", "X", "Y", "Z", "VX", "VY", "VZ"])?;
    let epoch = match optional_text(state_vector, "EPOCH")? {
        Some(epoch) => epoch,
        None => optional_text(metadata, "EPOCH")?
            .ok_or_else(|| FormatError::Xml { path: format!("{}/EPOCH", state_vector.path), message: "missing EPOCH".to_string() })?,
    };
    let state = StateVector {
        epoch,
        position: [required_number(state_vector, "X")?, required_number(state_vector, "Y")?, required_number(state_vector, "Z")?],
        velocity: [required_number(state_vector, "VX")?, required_number(state_vector, "VY")?, required_number(state_vector, "VZ")?],
    };
    let covariance = match child(data, "COVARIANCEMATRIX") {
        Some(element) => Some(covariance_matrix(element)?),
        None => None,
    };
    Ok(Opm { version, creation_date, originator, object_name, object_id, center_name, ref_frame, time_system, state, covariance, extra: Vec::new() })
}

pub fn parse_omm_xml(text: &str) -> Result<Omm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "OMM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected an OMM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let segment = required_child(body, "SEGMENT")?;
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(
        metadata,
        &["OBJECT_NAME", "OBJECT_ID", "CENTER_NAME", "REF_FRAME", "TIME_SYSTEM", "EPOCH", "MEAN_ELEMENT_THEORY", "REF_FRAME_EPOCH"],
    )?;
    let object_name = required_text(metadata, "OBJECT_NAME")?;
    let object_id = optional_text(metadata, "OBJECT_ID")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame = required_text(metadata, "REF_FRAME")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let metadata_epoch = optional_text(metadata, "EPOCH")?;
    let data = required_child(segment, "DATA")?;
    let mean_fields =
        ["EPOCH", "SEMI_MAJOR_AXIS", "ECCENTRICITY", "INCLINATION", "RA_OF_ASC_NODE", "ARG_OF_PERICENTER", "MEAN_ANOMALY", "GM", "MEAN_MOTION"];
    let mut data_allowed = vec!["MEANELEMENTS", "COMMENT"];
    data_allowed.extend(mean_fields.iter().copied());
    check_container(data, &data_allowed)?;
    let mean_elements = match child(data, "MEANELEMENTS") {
        Some(element) => element,
        None => data,
    };
    check_container(mean_elements, &mean_fields)?;
    let epoch = match optional_text(mean_elements, "EPOCH")? {
        Some(epoch) => epoch,
        None => {
            metadata_epoch.ok_or_else(|| FormatError::Xml { path: format!("{}/EPOCH", mean_elements.path), message: "missing EPOCH".to_string() })?
        }
    };
    Ok(Omm {
        version,
        creation_date,
        originator,
        object_name,
        object_id,
        center_name,
        ref_frame,
        time_system,
        epoch,
        semi_major_axis_km: required_number(mean_elements, "SEMI_MAJOR_AXIS")?,
        eccentricity: required_number(mean_elements, "ECCENTRICITY")?,
        inclination_deg: required_number(mean_elements, "INCLINATION")?,
        raan_deg: required_number(mean_elements, "RA_OF_ASC_NODE")?,
        arg_pericenter_deg: required_number(mean_elements, "ARG_OF_PERICENTER")?,
        mean_anomaly_deg: required_number(mean_elements, "MEAN_ANOMALY")?,
        gm_km3_s2: required_number(mean_elements, "GM")?,
        mean_motion_rev_day: optional_number(mean_elements, "MEAN_MOTION")?,
        extra: Vec::new(),
    })
}

pub fn parse_opm(text: &str) -> Result<Opm, FormatError> {
    parse_opm_xml(text)
}

pub fn write_opm(opm: &Opm) -> String {
    write_opm_xml(opm)
}

pub fn parse_omm(text: &str) -> Result<Omm, FormatError> {
    parse_omm_xml(text)
}

pub fn write_omm(omm: &Omm) -> String {
    write_omm_xml(omm)
}

fn escape_text(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn escape_attribute(value: &str) -> String {
    escape_text(value).replace('"', "&quot;")
}

fn xml_number(value: f64) -> String {
    if value == 0.0 { "0.0".to_string() } else { format!("{value}") }
}

fn push_leaf(out: &mut String, indent: &str, name: &str, text: &str) {
    out.push_str(indent);
    out.push('<');
    out.push_str(name);
    out.push('>');
    out.push_str(&escape_text(text));
    out.push_str("</");
    out.push_str(name);
    out.push_str(">\n");
}

fn push_number(out: &mut String, indent: &str, name: &str, value: f64) {
    push_leaf(out, indent, name, &xml_number(value));
}

pub fn write_opm_xml(opm: &Opm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n");
    out.push_str("  <opm version=\"");
    out.push_str(&escape_attribute(&opm.version));
    out.push_str("\">\n");
    out.push_str("    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &opm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &opm.originator);
    out.push_str("    </header>\n    <body>\n      <segment>\n        <metadata>\n");
    push_leaf(&mut out, "          ", "OBJECT_NAME", &opm.object_name);
    if let Some(object_id) = &opm.object_id {
        push_leaf(&mut out, "          ", "OBJECT_ID", object_id);
    }
    push_leaf(&mut out, "          ", "CENTER_NAME", &opm.center_name);
    push_leaf(&mut out, "          ", "REF_FRAME", &opm.ref_frame);
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &opm.time_system);
    out.push_str("        </metadata>\n        <data>\n          <stateVector>\n");
    push_leaf(&mut out, "            ", "EPOCH", &opm.state.epoch);
    push_number(&mut out, "            ", "X", opm.state.position[0]);
    push_number(&mut out, "            ", "Y", opm.state.position[1]);
    push_number(&mut out, "            ", "Z", opm.state.position[2]);
    push_number(&mut out, "            ", "VX", opm.state.velocity[0]);
    push_number(&mut out, "            ", "VY", opm.state.velocity[1]);
    push_number(&mut out, "            ", "VZ", opm.state.velocity[2]);
    out.push_str("          </stateVector>\n");
    if let Some(covariance) = &opm.covariance {
        out.push_str("          <covarianceMatrix>\n");
        for row in 0..6 {
            for column in 0..=row {
                push_number(&mut out, "            ", covariance_name(row, column), covariance.matrix[row][column]);
            }
        }
        out.push_str("          </covarianceMatrix>\n");
    }
    out.push_str("        </data>\n      </segment>\n    </body>\n  </opm>\n</ndm>\n");
    out
}

pub fn write_omm_xml(omm: &Omm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n");
    out.push_str("  <omm version=\"");
    out.push_str(&escape_attribute(&omm.version));
    out.push_str("\">\n");
    out.push_str("    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &omm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &omm.originator);
    out.push_str("    </header>\n    <body>\n      <segment>\n        <metadata>\n");
    push_leaf(&mut out, "          ", "OBJECT_NAME", &omm.object_name);
    if let Some(object_id) = &omm.object_id {
        push_leaf(&mut out, "          ", "OBJECT_ID", object_id);
    }
    push_leaf(&mut out, "          ", "CENTER_NAME", &omm.center_name);
    push_leaf(&mut out, "          ", "REF_FRAME", &omm.ref_frame);
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &omm.time_system);
    out.push_str("        </metadata>\n        <data>\n          <meanElements>\n");
    push_leaf(&mut out, "            ", "EPOCH", &omm.epoch);
    push_number(&mut out, "            ", "SEMI_MAJOR_AXIS", omm.semi_major_axis_km);
    push_number(&mut out, "            ", "ECCENTRICITY", omm.eccentricity);
    push_number(&mut out, "            ", "INCLINATION", omm.inclination_deg);
    push_number(&mut out, "            ", "RA_OF_ASC_NODE", omm.raan_deg);
    push_number(&mut out, "            ", "ARG_OF_PERICENTER", omm.arg_pericenter_deg);
    push_number(&mut out, "            ", "MEAN_ANOMALY", omm.mean_anomaly_deg);
    push_number(&mut out, "            ", "GM", omm.gm_km3_s2);
    if let Some(mean_motion) = omm.mean_motion_rev_day {
        push_number(&mut out, "            ", "MEAN_MOTION", mean_motion);
    }
    out.push_str("          </meanElements>\n        </data>\n      </segment>\n    </body>\n  </omm>\n</ndm>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPM: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm xmlns:xsi=\"urn:test\" xsi:schemaLocation=\"test\">\n  <opm id=\"OPM-ID\" version=\"2.0\">\n    <header>\n      <CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>\n      <ORIGINATOR>TEST &amp; CO</ORIGINATOR>\n    </header>\n    <body>\n      <segment>\n        <metadata>\n          <OBJECT_NAME>SAT&#45;A</OBJECT_NAME>\n          <OBJECT_ID>2026-001A</OBJECT_ID>\n          <CENTER_NAME>EARTH</CENTER_NAME>\n          <REF_FRAME>ICRF</REF_FRAME>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        </metadata>\n        <data>\n          <stateVector>\n            <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n            <X>7000.0</X><Y>10.0</Y><Z>20.0</Z>\n            <VX>0.1</VX><VY>7.5</VY><VZ>0.2</VZ>\n          </stateVector>\n          <covarianceMatrix>\n            <CX_X>1.0</CX_X>\n            <CY_X>0.1</CY_X>\n            <CY_Y>2.0</CY_Y>\n          </covarianceMatrix>\n        </data>\n      </segment>\n    </body>\n  </opm>\n</ndm>\n";

    const OMM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <omm version=\"2.0\">\n    <header><CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE><ORIGINATOR>TEST</ORIGINATOR></header>\n    <body><segment>\n      <metadata>\n        <OBJECT_NAME>SAT-A</OBJECT_NAME>\n        <OBJECT_ID>2026-001A</OBJECT_ID>\n        <CENTER_NAME>EARTH</CENTER_NAME>\n        <REF_FRAME>TEME</REF_FRAME>\n        <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        <MEAN_ELEMENT_THEORY>SGP4</MEAN_ELEMENT_THEORY>\n      </metadata>\n      <data><meanElements>\n        <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n        <SEMI_MAJOR_AXIS>7000.0</SEMI_MAJOR_AXIS>\n        <ECCENTRICITY>0.001</ECCENTRICITY>\n        <INCLINATION>51.6</INCLINATION>\n        <RA_OF_ASC_NODE>100.0</RA_OF_ASC_NODE>\n        <ARG_OF_PERICENTER>90.0</ARG_OF_PERICENTER>\n        <MEAN_ANOMALY>270.0</MEAN_ANOMALY>\n        <GM>398600.4418</GM>\n        <MEAN_MOTION>15.5</MEAN_MOTION>\n      </meanElements></data>\n    </segment></body>\n  </omm>\n</ndm>\n";

    #[test]
    fn opm_xml_round_trip_and_determinism() {
        let opm = parse_opm_xml(OPM).unwrap();
        assert_eq!(opm.version, "2.0");
        assert_eq!(opm.originator, "TEST & CO");
        assert_eq!(opm.object_name, "SAT-A");
        assert_eq!(opm.object_id.as_deref(), Some("2026-001A"));
        assert_eq!(opm.state.position, [7000.0, 10.0, 20.0]);
        let covariance = opm.covariance.as_ref().unwrap();
        assert_eq!(covariance.get(0, 0), 1.0);
        assert_eq!(covariance.get(1, 0), 0.1);
        assert_eq!(covariance.get(0, 1), 0.1);
        let text = write_opm_xml(&opm);
        assert_eq!(text, write_opm_xml(&opm));
        assert_eq!(parse_opm_xml(&text).unwrap(), opm);
        assert!(text.contains("<CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>"));
    }

    #[test]
    fn omm_xml_round_trip_and_direct_mean_fields() {
        let omm = parse_omm_xml(OMM).unwrap();
        assert_eq!(omm.object_name, "SAT-A");
        assert_eq!(omm.semi_major_axis_km, 7000.0);
        assert_eq!(omm.mean_motion_rev_day, Some(15.5));
        let text = write_omm_xml(&omm);
        assert_eq!(text, write_omm_xml(&omm));
        assert_eq!(parse_omm_xml(&text).unwrap(), omm);
        let direct = OMM.replace("<meanElements>", "").replace("</meanElements>", "");
        let parsed = parse_omm_xml(&direct).unwrap();
        assert_eq!(parsed.mean_anomaly_deg, 270.0);
    }

    #[test]
    fn unknown_elements_and_values_report_paths() {
        let unknown = OPM.replace("<OBJECT_NAME>SAT&#45;A</OBJECT_NAME>", "<OBJECT_NAME>SAT-A</OBJECT_NAME><BOGUS>1</BOGUS>");
        assert!(matches!(parse_opm_xml(&unknown), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/BOGUS")));
        let bad_number = OPM.replace("<X>7000.0</X>", "<X>NaN</X>");
        assert!(
            matches!(parse_opm_xml(&bad_number), Err(FormatError::Xml { path, .. }) if path.ends_with("/STATVECTOR/X") || path.ends_with("/STATEVECTOR/X"))
        );
        let missing = OPM.replace("<header>", "<header><BOGUS>1</BOGUS>");
        assert!(matches!(parse_opm_xml(&missing), Err(FormatError::Xml { path, .. }) if path.ends_with("/HEADER/BOGUS")));
        let unknown_entity = OPM.replace("TEST &amp; CO", "TEST &custom; CO");
        assert!(matches!(parse_opm_xml(&unknown_entity), Err(FormatError::Xml { path, .. }) if path.ends_with("/ORIGINATOR")));
        let doctype = "<?xml version=\"1.0\"?><!DOCTYPE ndm [<!ENTITY x \"y\">]><ndm></ndm>";
        assert!(matches!(parse_opm_xml(doctype), Err(FormatError::Xml { .. })));
        let bad_omm = OMM.replace("<GM>398600.4418</GM>", "<GM>398600.4418</GM><BOGUS>1</BOGUS>");
        assert!(matches!(parse_omm_xml(&bad_omm), Err(FormatError::Xml { path, .. }) if path.contains("MEANELEMENTS")));
    }

    #[test]
    fn missing_required_elements_report_paths() {
        let missing = OPM.replace("<CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>", "");
        assert!(matches!(parse_opm_xml(&missing), Err(FormatError::Xml { path, .. }) if path.ends_with("/HEADER/CREATION_DATE")));
        let missing_state = OPM.replace("<X>7000.0</X>", "");
        assert!(matches!(parse_opm_xml(&missing_state), Err(FormatError::Xml { path, .. }) if path.ends_with("/STATEVECTOR/X")));
        let missing_gm = OMM.replace("<GM>398600.4418</GM>", "");
        assert!(matches!(parse_omm_xml(&missing_gm), Err(FormatError::Xml { path, .. }) if path.contains("GM")));
        let root = "<foo><opm version=\"2.0\"/></foo>";
        assert!(matches!(parse_opm_xml(root), Err(FormatError::Xml { path, .. }) if path == "/FOO"));
    }

    #[test]
    fn limits_and_malformed_xml_are_rejected() {
        assert!(matches!(parse_opm_xml(&"x".repeat(MAX_XML_BYTES + 1)), Err(FormatError::TooLarge)));
        let depth = "<?xml version=\"1.0\"?><a>".to_string() + &"<b>".repeat(MAX_XML_DEPTH + 2);
        assert!(matches!(parse_opm_xml(&depth), Err(FormatError::Xml { .. })));
        let unclosed = "<?xml version=\"1.0\"?><ndm><opm version=\"2.0\">";
        assert!(matches!(parse_opm_xml(unclosed), Err(FormatError::Xml { .. })));
        let mismatched = "<?xml version=\"1.0\"?><ndm><opm version=\"2.0\"></omm></ndm>";
        assert!(matches!(parse_opm_xml(mismatched), Err(FormatError::Xml { .. })));
        let duplicate_attribute = "<?xml version=\"1.0\"?><ndm><opm version=\"2.0\" version=\"2.1\"></opm></ndm>";
        assert!(matches!(parse_opm_xml(duplicate_attribute), Err(FormatError::Xml { .. })));
        let mut many = "<?xml version=\"1.0\"?><ndm>".to_string();
        for _ in 0..MAX_XML_ELEMENTS {
            many.push_str("<a/>");
        }
        many.push_str("</ndm>");
        assert!(matches!(parse_opm_xml(&many), Err(FormatError::Xml { .. })));
    }
}
