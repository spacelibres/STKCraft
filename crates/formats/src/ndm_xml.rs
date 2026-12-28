//! Bounded, dependency-free NDM/XML.
//!
//! The parser is hand-written: no external XML crate, no DTD/DOCTYPE, no custom entities. It
//! bounds message size, element count, nesting depth and text size, decodes only the five XML
//! entities plus numeric character references, and reports element paths on every error.
//!
//! Supported payloads: OPM, OMM, OEM, TDM, CDM, ADM (AEM/APM/ACM) and PRM core fields. TDM carries
//! multiple segments with metadata, observation epochs, typed observation values and optional
//! SIGMA; CDM carries the two objects, conjunction metadata and collision distance/speed/
//! probability. AEM/ACM carry attitude segments and quaternion states, APM carries one attitude
//! state with optional quaternion rates, and PRM carries pointing requests and attitude states.
//!
//! Unknown-element policy: structural and leaf elements outside the documented NDM subset are
//! rejected with their element path. COMMENT elements are ignored. Optional standard elements that
//! are not part of the core model (MEAN_ELEMENT_THEORY, OMM REF_FRAME_EPOCH,
//! MESSAGE_ID, OBJECT1_ID/OBJECT2_ID) are accepted and ignored. TDM observation element names are
//! a documented whitelist of measurement types; unknown names fail with the observation path.
//! Writers emit a deterministic, indented document with fixed element order.
//! OEM uses a stricter, unqualified profile. See [parse_oem_xml] for supported fields.

use std::collections::BTreeMap;

mod oem;
pub use oem::{parse_oem_xml, write_oem_xml};

use crate::FormatError;
use crate::ccsds::{AdmSegment, Aem, Apm, AttitudeState, Cdm, ExtraField, MAX_VALUE, Omm, Opm, Prm, covariance_lower_triangle, covariance_name, opm};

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
    unqualified: bool,
}

impl<'a> XmlParser<'a> {
    fn new(text: &'a str, unqualified: bool) -> Self {
        let bytes = text.len();
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        stkcraft_trace::function_result(
            "formats::ndm_xml::XmlParser::new",
            || stkcraft_trace::json!({"input": {"bytes": bytes, "unqualified": unqualified}, "output": {"bytes": text.len()}}),
        );
        Self { text, position: 0, elements: 0, unqualified }
    }

    fn remaining(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn starts_with(&self, needle: &str) -> bool {
        self.remaining().starts_with(needle)
    }

    fn skip_whitespace(&mut self) {
        let start = self.position;
        while let Some(character) = self.remaining().chars().next() {
            if matches!(character, ' ' | '\t' | '\n' | '\r') || (!self.unqualified && character.is_whitespace()) {
                self.position += character.len_utf8();
            } else {
                break;
            }
        }
        stkcraft_trace::function_result("formats::ndm_xml::XmlParser::skip_whitespace", || {
            stkcraft_trace::json!({
                "input": {"byte_offset": start, "unqualified": self.unqualified},
                "output": {"byte_offset": self.position}
            })
        });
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
        let result = (|| {
            if self.position == start {
                return Err(self.error(path, "expected an element or attribute name"));
            }
            let raw = self.text.get(start..self.position).ok_or_else(|| self.error(path, "invalid name boundary"))?;
            if !self.unqualified {
                return Ok(local_name(raw));
            }
            // A prefix or a case change must never masquerade as an OEM element or unit.
            // Limit path growth too: every descendant stores a copy of its parents' names.
            if raw.len() > 64 || path.len() > 128 || raw.contains(':') || raw == "xmlns" {
                return Err(self.error(path, "expected a bounded, unqualified XML name"));
            }
            match self.text.as_bytes().get(start.saturating_sub(1)) {
                Some(b'<' | b'/') => {}
                Some(b' ' | b'\t' | b'\r' | b'\n') if matches!(raw, "id" | "version" | "units") => {}
                _ => return Err(self.error(path, "unexpected or unseparated OEM attribute")),
            }
            Ok(raw.to_owned())
        })();
        stkcraft_trace::function_result("formats::ndm_xml::XmlParser::read_name", || {
            stkcraft_trace::json!({
                "input": {"byte_offset": start, "unqualified": self.unqualified},
                "output": {"bytes": result.as_ref().ok().map(String::len)},
                "error_class": result.as_ref().err().map(FormatError::class),
            })
        });
        result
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
    let result = if text.len() > MAX_XML_BYTES { Err(FormatError::TooLarge) } else { XmlParser::new(text, false).parse_document() };
    stkcraft_trace::function_result("formats::ndm_xml::parse_document", || {
        stkcraft_trace::json!({
            "input": {"bytes": text.len()},
            "output": {"children": result.as_ref().ok().map(|root| root.children.len())},
            "error_class": result.as_ref().err().map(FormatError::class),
        })
    });
    result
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
        check_container(root, &["OPM", "OMM", "TDM", "CDM", "AEM", "APM", "ACM", "PRM"])?;
        let mut payload = None;
        let mut kind = "";
        for child in &root.children {
            if child.name == "COMMENT" {
                continue;
            }
            if matches!(child.name.as_str(), "OPM" | "OMM" | "TDM" | "CDM" | "AEM" | "APM" | "ACM" | "PRM") {
                if payload.is_some() {
                    return Err(FormatError::Xml { path: root.path.clone(), message: "expected exactly one NDM payload".to_string() });
                }
                payload = Some(child);
                kind = match child.name.as_str() {
                    "OPM" => "OPM",
                    "OMM" => "OMM",
                    "TDM" => "TDM",
                    "CDM" => "CDM",
                    "AEM" => "AEM",
                    "APM" => "APM",
                    "ACM" => "ACM",
                    _ => "PRM",
                };
            }
        }
        let payload = payload.ok_or_else(|| FormatError::Xml { path: root.path.clone(), message: "missing OPM or OMM payload".to_string() })?;
        Ok((payload, kind))
    } else if matches!(root.name.as_str(), "OPM" | "OMM" | "TDM" | "CDM" | "AEM" | "APM" | "ACM" | "PRM") {
        let kind = match root.name.as_str() {
            "OPM" => "OPM",
            "OMM" => "OMM",
            "TDM" => "TDM",
            "CDM" => "CDM",
            "AEM" => "AEM",
            "APM" => "APM",
            "ACM" => "ACM",
            _ => "PRM",
        };
        Ok((root, kind))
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

// OPM metadata has no repeated fields in this profile. Never select the
// first of two conflicting epochs, frame declarations or covariance blocks.
fn opm_container(element: &XmlElement, allowed: &[&str]) -> Result<(), FormatError> {
    let result = (|| {
        check_container(element, allowed)?;
        let mut seen = std::collections::BTreeSet::new();
        for item in &element.children {
            if item.name != "COMMENT"
                && !matches!(item.name.as_str(), "HEADER" | "BODY" | "SEGMENT" | "METADATA" | "DATA" | "STATEVECTOR" | "COVARIANCEMATRIX")
                && (!item.attributes.is_empty()
                    || item.text.len() > crate::ccsds::MAX_TEXT
                    || item.text.trim().chars().any(char::is_control)
                    || !item.children.is_empty())
            {
                return Err(FormatError::Xml { path: item.path.clone(), message: "invalid OPM metadata field".into() });
            }
            if item.name != "COMMENT" && !seen.insert(item.name.as_str()) {
                return Err(FormatError::Xml { path: item.path.clone(), message: "duplicate OPM element".into() });
            }
        }
        Ok(())
    })();
    stkcraft_trace::function_result("formats::ndm_xml::opm_container", || {
        stkcraft_trace::json!({
            "input":{"children":element.children.len(),"allowed":allowed.len()},
            "output":{"valid":result.is_ok()},"error_class":result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

fn opm_fields(element: &XmlElement, numbers: &mut opm::Numbers, covariance: bool) -> Result<(), FormatError> {
    let result = (|| {
        if !element.text.trim().is_empty() {
            return Err(FormatError::Xml { path: element.path.clone(), message: "unexpected OPM text".into() });
        }
        let label = if covariance { "COV_REF_FRAME" } else { "EPOCH" };
        let mut seen_label = false;
        for item in &element.children {
            if item.name == "COMMENT" {
                continue;
            }
            let error = |msg: &str| FormatError::Xml { path: item.path.clone(), message: msg.into() };
            // A multiline label could become a second KVN assignment on export.
            // A nested element would let a partial number survive as plain text.
            if !item.children.is_empty() || item.text.len() > crate::ccsds::MAX_TEXT || item.text.trim().chars().any(char::is_control) {
                return Err(error("invalid OPM scalar content"));
            }
            if item.name == label {
                if !item.attributes.is_empty() {
                    return Err(error("unexpected OPM label attribute"));
                }
                if seen_label {
                    return Err(error("duplicate OPM label"));
                }
                seen_label = true;
                continue;
            }
            let name = opm::canonical(&item.name);
            if opm::COMPONENTS.contains(&name) == covariance || item.attributes.keys().any(|key| key != "UNITS") {
                return Err(error("unexpected OPM field or attribute"));
            }
            if !numbers.record(name, &leaf_text(item)?, item.attribute("UNITS")).map_err(error)? {
                return Err(error("unknown OPM component"));
            }
        }
        Ok(())
    })();
    stkcraft_trace::function_result("formats::ndm_xml::opm_fields", || {
        stkcraft_trace::json!({
            "input":{"children":element.children.len(),"covariance":covariance},
            "output":{"valid":result.is_ok()},"error_class":result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

pub fn parse_opm_xml(text: &str) -> Result<Opm, FormatError> {
    let result: Result<Opm, FormatError> = (|| {
        let root = parse_document(text)?;
        let (payload, kind) = root_payload(&root)?;
        if kind != "OPM" {
            return Err(FormatError::Xml { path: payload.path.clone(), message: "expected an OPM payload".to_string() });
        }
        let version = version_value(&root, payload, kind)?;
        opm_container(payload, &["HEADER", "BODY"])?;
        let header = required_child(payload, "HEADER")?;
        opm_container(header, &["CREATION_DATE", "ORIGINATOR"])?;
        let creation_date = required_text(header, "CREATION_DATE")?;
        let originator = required_text(header, "ORIGINATOR")?;
        let body = required_child(payload, "BODY")?;
        opm_container(body, &["SEGMENT"])?;
        let segment = required_child(body, "SEGMENT")?;
        opm_container(segment, &["METADATA", "DATA"])?;
        let metadata = required_child(segment, "METADATA")?;
        opm_container(metadata, &["OBJECT_NAME", "OBJECT_ID", "CENTER_NAME", "REF_FRAME", "TIME_SYSTEM", "EPOCH", "REF_FRAME_EPOCH"])?;
        let object_name = required_text(metadata, "OBJECT_NAME")?;
        let object_id = optional_text(metadata, "OBJECT_ID")?;
        let center_name = required_text(metadata, "CENTER_NAME")?;
        let ref_frame = required_text(metadata, "REF_FRAME")?;
        let time_system = required_text(metadata, "TIME_SYSTEM")?;
        let data = required_child(segment, "DATA")?;
        opm_container(data, &["STATEVECTOR", "COVARIANCEMATRIX"])?;
        let state_vector = required_child(data, "STATEVECTOR")?;
        let mut numbers = opm::Numbers::default();
        opm_fields(state_vector, &mut numbers, false)?;
        let epoch = match (optional_text(state_vector, "EPOCH")?, optional_text(metadata, "EPOCH")?) {
            (Some(v), None) | (None, Some(v)) => v,
            _ => return Err(FormatError::Xml { path: format!("{}/EPOCH", state_vector.path), message: "expected exactly one epoch".into() }),
        };
        let state = numbers
            .state(epoch)
            .map_err(|key| FormatError::Xml { path: format!("{}/{key}", state_vector.path), message: "missing state component".into() })?;
        let block = child(data, "COVARIANCEMATRIX");
        let mut extra = Vec::new();
        if let Some(element) = block {
            opm_fields(element, &mut numbers, true)?;
            if let Some(value) = optional_text(element, "COV_REF_FRAME")? {
                extra.push(ExtraField { key: "COV_REF_FRAME".into(), value });
            }
        }
        // Preserve the frame epoch even for consumers that cannot evaluate it.
        if let Some(value) = optional_text(metadata, "REF_FRAME_EPOCH")? {
            extra.push(ExtraField { key: "REF_FRAME_EPOCH".into(), value });
        }
        let covariance = numbers
            .covariance(block.is_some())
            .map_err(|message| FormatError::Xml { path: format!("{}/COVARIANCEMATRIX", data.path), message: message.into() })?;
        Ok(Opm { version, creation_date, originator, object_name, object_id, center_name, ref_frame, time_system, state, covariance, extra })
    })();
    stkcraft_trace::function_result("formats::ndm_xml::parse_opm_xml", || {
        stkcraft_trace::json!({
            "input":{"bytes":text.len(),"source":"CCSDS ODM OPM","units":["km","km/s"]},
            "output":{"covariance":result.as_ref().ok().map(|opm| opm.covariance.is_some())},"error_class":result.as_ref().err().map(FormatError::class)
        })
    });
    result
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

#[derive(Clone, Debug, PartialEq)]
pub struct XmlObservationValue {
    pub kind: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct XmlTdmObservation {
    pub epoch: String,
    pub values: Vec<XmlObservationValue>,
    pub sigma: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct XmlTdmSegment {
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub participant_1: String,
    pub participant_2: Option<String>,
    pub mode: Option<String>,
    pub path: Option<String>,
    pub observations: Vec<XmlTdmObservation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct XmlTdm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub segments: Vec<XmlTdmSegment>,
}

const TDM_OBSERVATION_TYPES: [&str; 18] = [
    "RANGE",
    "RANGE_RATE",
    "DOPPLER",
    "DOPPLER_INSTANTANEOUS",
    "DOPPLER_AVERAGE",
    "ANGLE_1",
    "ANGLE_2",
    "TRANSMIT_FREQ_1",
    "TRANSMIT_FREQ_2",
    "RECEIVE_FREQ_1",
    "RECEIVE_FREQ_2",
    "CLOCK_BIAS",
    "CLOCK_DRIFT",
    "OBSERVATION",
    "VALUE",
    "SIGMA",
    "TRANSMIT_BAND",
    "RECEIVE_BAND",
];

fn is_tdm_observation_type(name: &str) -> bool {
    TDM_OBSERVATION_TYPES.contains(&name)
}

fn parse_tdm_observation(element: &XmlElement) -> Result<XmlTdmObservation, FormatError> {
    let mut allowed = vec!["EPOCH", "SIGMA", "COMMENT"];
    allowed.extend(TDM_OBSERVATION_TYPES);
    check_container(element, &allowed)?;
    let epoch = required_text(element, "EPOCH")?;
    let sigma = optional_number(element, "SIGMA")?;
    let mut values = Vec::new();
    for child in &element.children {
        if matches!(child.name.as_str(), "EPOCH" | "SIGMA" | "COMMENT") {
            continue;
        }
        if !is_tdm_observation_type(&child.name) {
            return Err(FormatError::Xml { path: child.path.clone(), message: "unknown TDM observation type".to_string() });
        }
        values.push(XmlObservationValue { kind: child.name.clone(), value: number_value(child)? });
    }
    if values.is_empty() {
        return Err(FormatError::Xml { path: element.path.clone(), message: "TDM observation has no values".to_string() });
    }
    Ok(XmlTdmObservation { epoch, values, sigma })
}

pub fn parse_tdm_xml(text: &str) -> Result<XmlTdm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "TDM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected a TDM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR", "MESSAGE_ID"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let mut segments = Vec::new();
    for segment in body.children.iter().filter(|child| child.name == "SEGMENT") {
        check_container(segment, &["METADATA", "DATA"])?;
        let metadata = required_child(segment, "METADATA")?;
        check_container(metadata, &["TIME_SYSTEM", "START_TIME", "STOP_TIME", "PARTICIPANT_1", "PARTICIPANT_2", "MODE", "PATH"])?;
        let time_system = required_text(metadata, "TIME_SYSTEM")?;
        let start_time = required_text(metadata, "START_TIME")?;
        let stop_time = required_text(metadata, "STOP_TIME")?;
        let participant_1 = required_text(metadata, "PARTICIPANT_1")?;
        let participant_2 = optional_text(metadata, "PARTICIPANT_2")?;
        let mode = optional_text(metadata, "MODE")?;
        let path = optional_text(metadata, "PATH")?;
        let data = required_child(segment, "DATA")?;
        check_container(data, &["OBSERVATION"])?;
        let mut observations = Vec::new();
        for observation in data.children.iter().filter(|child| child.name == "OBSERVATION") {
            observations.push(parse_tdm_observation(observation)?);
        }
        if observations.is_empty() {
            return Err(FormatError::Xml { path: data.path.clone(), message: "TDM segment has no observations".to_string() });
        }
        segments.push(XmlTdmSegment { time_system, start_time, stop_time, participant_1, participant_2, mode, path, observations });
    }
    if segments.is_empty() {
        return Err(FormatError::Xml { path: body.path.clone(), message: "TDM has no segments".to_string() });
    }
    Ok(XmlTdm { version, creation_date, originator, segments })
}

pub fn parse_cdm_xml(text: &str) -> Result<Cdm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "CDM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected a CDM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR", "MESSAGE_FOR", "MESSAGE_ID"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let segment = required_child(body, "SEGMENT")?;
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(
        metadata,
        &["OBJECT1", "OBJECT2", "OBJECT1_ID", "OBJECT2_ID", "CENTER_NAME", "REF_FRAME", "TIME_SYSTEM", "START_TIME", "STOP_TIME"],
    )?;
    let object1 = required_text(metadata, "OBJECT1")?;
    let object2 = required_text(metadata, "OBJECT2")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame = required_text(metadata, "REF_FRAME")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let start_time = required_text(metadata, "START_TIME")?;
    let stop_time = required_text(metadata, "STOP_TIME")?;
    let data = required_child(segment, "DATA")?;
    let conjunction_fields = ["MISS_DISTANCE", "RELATIVE_SPEED", "COLLISION_PROBABILITY", "COLLISION_PROBABILITY_METHOD"];
    let data_allowed = ["CONJUNCTION", "MISS_DISTANCE", "RELATIVE_SPEED", "COLLISION_PROBABILITY", "COLLISION_PROBABILITY_METHOD"];
    check_container(data, &data_allowed)?;
    let conjunction = child(data, "CONJUNCTION").unwrap_or(data);
    check_container(conjunction, &conjunction_fields)?;
    let miss_distance_km = required_number(conjunction, "MISS_DISTANCE")?;
    let relative_speed_km_s = required_number(conjunction, "RELATIVE_SPEED")?;
    let collision_probability = required_number(conjunction, "COLLISION_PROBABILITY")?;
    if miss_distance_km < 0.0 {
        return Err(FormatError::Xml { path: format!("{}/MISS_DISTANCE", conjunction.path), message: "must be non-negative".to_string() });
    }
    if relative_speed_km_s < 0.0 {
        return Err(FormatError::Xml { path: format!("{}/RELATIVE_SPEED", conjunction.path), message: "must be non-negative".to_string() });
    }
    if !(0.0..=1.0).contains(&collision_probability) {
        return Err(FormatError::Xml { path: format!("{}/COLLISION_PROBABILITY", conjunction.path), message: "must be within [0, 1]".to_string() });
    }
    let collision_probability_method = optional_text(conjunction, "COLLISION_PROBABILITY_METHOD")?;
    Ok(Cdm {
        version,
        creation_date,
        originator,
        object1,
        object2,
        center_name,
        ref_frame,
        time_system,
        start_time,
        stop_time,
        miss_distance_km,
        relative_speed_km_s,
        collision_probability,
        collision_probability_method,
        extra: Vec::new(),
    })
}

fn safe_element_name(name: &str) -> &str {
    if !name.is_empty() && name.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')) {
        name
    } else {
        "OBSERVATION"
    }
}

pub fn write_tdm_xml(tdm: &XmlTdm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n");
    out.push_str("  <tdm version=\"");
    out.push_str(&escape_attribute(&tdm.version));
    out.push_str("\">\n");
    out.push_str("    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &tdm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &tdm.originator);
    out.push_str("    </header>\n    <body>\n");
    for segment in &tdm.segments {
        out.push_str("      <segment>\n        <metadata>\n");
        push_leaf(&mut out, "          ", "TIME_SYSTEM", &segment.time_system);
        push_leaf(&mut out, "          ", "START_TIME", &segment.start_time);
        push_leaf(&mut out, "          ", "STOP_TIME", &segment.stop_time);
        push_leaf(&mut out, "          ", "PARTICIPANT_1", &segment.participant_1);
        if let Some(participant_2) = &segment.participant_2 {
            push_leaf(&mut out, "          ", "PARTICIPANT_2", participant_2);
        }
        if let Some(mode) = &segment.mode {
            push_leaf(&mut out, "          ", "MODE", mode);
        }
        if let Some(path) = &segment.path {
            push_leaf(&mut out, "          ", "PATH", path);
        }
        out.push_str("        </metadata>\n        <data>\n");
        for observation in &segment.observations {
            out.push_str("          <observation>\n");
            push_leaf(&mut out, "            ", "EPOCH", &observation.epoch);
            for value in &observation.values {
                push_number(&mut out, "            ", safe_element_name(&value.kind), value.value);
            }
            if let Some(sigma) = observation.sigma {
                push_number(&mut out, "            ", "SIGMA", sigma);
            }
            out.push_str("          </observation>\n");
        }
        out.push_str("        </data>\n      </segment>\n");
    }
    out.push_str("    </body>\n  </tdm>\n</ndm>\n");
    out
}

pub fn write_cdm_xml(cdm: &Cdm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n");
    out.push_str("  <cdm version=\"");
    out.push_str(&escape_attribute(&cdm.version));
    out.push_str("\">\n");
    out.push_str("    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &cdm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &cdm.originator);
    out.push_str("    </header>\n    <body>\n      <segment>\n        <metadata>\n");
    push_leaf(&mut out, "          ", "OBJECT1", &cdm.object1);
    push_leaf(&mut out, "          ", "OBJECT2", &cdm.object2);
    push_leaf(&mut out, "          ", "CENTER_NAME", &cdm.center_name);
    push_leaf(&mut out, "          ", "REF_FRAME", &cdm.ref_frame);
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &cdm.time_system);
    push_leaf(&mut out, "          ", "START_TIME", &cdm.start_time);
    push_leaf(&mut out, "          ", "STOP_TIME", &cdm.stop_time);
    out.push_str("        </metadata>\n        <data>\n          <conjunction>\n");
    push_number(&mut out, "            ", "MISS_DISTANCE", cdm.miss_distance_km);
    push_number(&mut out, "            ", "RELATIVE_SPEED", cdm.relative_speed_km_s);
    push_number(&mut out, "            ", "COLLISION_PROBABILITY", cdm.collision_probability);
    if let Some(method) = &cdm.collision_probability_method {
        push_leaf(&mut out, "            ", "COLLISION_PROBABILITY_METHOD", method);
    }
    out.push_str("          </conjunction>\n        </data>\n      </segment>\n    </body>\n  </cdm>\n</ndm>\n");
    out
}

pub fn parse_tdm(text: &str) -> Result<XmlTdm, FormatError> {
    parse_tdm_xml(text)
}

pub fn write_tdm(tdm: &XmlTdm) -> String {
    write_tdm_xml(tdm)
}

pub fn parse_cdm(text: &str) -> Result<Cdm, FormatError> {
    parse_cdm_xml(text)
}

pub fn write_cdm(cdm: &Cdm) -> String {
    write_cdm_xml(cdm)
}

fn parse_attitude_element(element: &XmlElement, fallback_epoch: Option<String>) -> Result<AttitudeState, FormatError> {
    check_container(element, &["EPOCH", "Q1", "Q2", "Q3", "QC", "Q1_DOT", "Q2_DOT", "Q3_DOT", "QC_DOT"])?;
    let epoch = match optional_text(element, "EPOCH")? {
        Some(epoch) => epoch,
        None => fallback_epoch.ok_or_else(|| FormatError::Xml { path: format!("{}/EPOCH", element.path), message: "missing EPOCH".to_string() })?,
    };
    let quaternion =
        [required_number(element, "Q1")?, required_number(element, "Q2")?, required_number(element, "Q3")?, required_number(element, "QC")?];
    let rate_keys = ["Q1_DOT", "Q2_DOT", "Q3_DOT", "QC_DOT"];
    let any_rate = rate_keys.iter().any(|key| child(element, key).is_some());
    let rates = if any_rate {
        Some([
            required_number(element, "Q1_DOT")?,
            required_number(element, "Q2_DOT")?,
            required_number(element, "Q3_DOT")?,
            required_number(element, "QC_DOT")?,
        ])
    } else {
        None
    };
    Ok(AttitudeState { epoch, quaternion, rates })
}

fn push_attitude_state(out: &mut String, indent: &str, state: &AttitudeState) {
    let nested = format!("{indent}  ");
    out.push_str(indent);
    out.push_str("<attitudeState>\n");
    push_leaf(out, &nested, "EPOCH", &state.epoch);
    push_number(out, &nested, "Q1", state.quaternion[0]);
    push_number(out, &nested, "Q2", state.quaternion[1]);
    push_number(out, &nested, "Q3", state.quaternion[2]);
    push_number(out, &nested, "QC", state.quaternion[3]);
    if let Some(rates) = &state.rates {
        let keys = ["Q1_DOT", "Q2_DOT", "Q3_DOT", "QC_DOT"];
        for (key, value) in keys.iter().zip(rates.iter()) {
            push_number(out, &nested, key, *value);
        }
    }
    out.push_str(indent);
    out.push_str("</attitudeState>\n");
}

fn parse_adm_segment(segment: &XmlElement) -> Result<AdmSegment, FormatError> {
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(
        metadata,
        &[
            "OBJECT_NAME",
            "OBJECT_ID",
            "CENTER_NAME",
            "REF_FRAME_A",
            "REF_FRAME_B",
            "TIME_SYSTEM",
            "START_TIME",
            "STOP_TIME",
            "INTERPOLATION",
            "INTERPOLATION_DEGREE",
        ],
    )?;
    let object_name = required_text(metadata, "OBJECT_NAME")?;
    let object_id = optional_text(metadata, "OBJECT_ID")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame_a = required_text(metadata, "REF_FRAME_A")?;
    let ref_frame_b = required_text(metadata, "REF_FRAME_B")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let start_time = required_text(metadata, "START_TIME")?;
    let stop_time = required_text(metadata, "STOP_TIME")?;
    let interpolation = optional_text(metadata, "INTERPOLATION")?;
    let interpolation_degree = match child(metadata, "INTERPOLATION_DEGREE") {
        Some(element) => {
            let number = number_value(element)?;
            if number < 0.0 || number > 64.0 || number.fract() != 0.0 {
                return Err(FormatError::Xml { path: element.path.clone(), message: "expected an integer in 0..=64".to_string() });
            }
            Some(number as u32)
        }
        None => None,
    };
    let data = required_child(segment, "DATA")?;
    check_container(data, &["ATTITUDESTATE"])?;
    let mut states = Vec::new();
    for state in data.children.iter().filter(|child| child.name == "ATTITUDESTATE") {
        states.push(parse_attitude_element(state, None)?);
    }
    if states.is_empty() {
        return Err(FormatError::Xml { path: data.path.clone(), message: "ADM segment has no attitude states".to_string() });
    }
    Ok(AdmSegment {
        object_name,
        object_id,
        center_name,
        ref_frame_a,
        ref_frame_b,
        time_system,
        start_time,
        stop_time,
        interpolation,
        interpolation_degree,
        states,
        extra: Vec::new(),
    })
}

fn parse_adm_xml(text: &str, expected: &str) -> Result<Aem, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != expected {
        return Err(FormatError::Xml { path: payload.path.clone(), message: format!("expected {expected} payload") });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR", "MESSAGE_ID"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let mut segments = Vec::new();
    for segment in body.children.iter().filter(|child| child.name == "SEGMENT") {
        segments.push(parse_adm_segment(segment)?);
    }
    if segments.is_empty() {
        return Err(FormatError::Xml { path: body.path.clone(), message: "ADM has no segments".to_string() });
    }
    Ok(Aem { version, creation_date, originator, segments, extra: Vec::new() })
}

pub fn parse_aem_xml(text: &str) -> Result<Aem, FormatError> {
    parse_adm_xml(text, "AEM")
}

pub fn parse_acm_xml(text: &str) -> Result<Aem, FormatError> {
    parse_adm_xml(text, "ACM")
}

pub fn parse_apm_xml(text: &str) -> Result<Apm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "APM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected APM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR", "MESSAGE_ID"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let segment = required_child(body, "SEGMENT")?;
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(metadata, &["OBJECT_NAME", "OBJECT_ID", "CENTER_NAME", "REF_FRAME_A", "REF_FRAME_B", "TIME_SYSTEM", "EPOCH"])?;
    let object_name = required_text(metadata, "OBJECT_NAME")?;
    let object_id = optional_text(metadata, "OBJECT_ID")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame_a = required_text(metadata, "REF_FRAME_A")?;
    let ref_frame_b = required_text(metadata, "REF_FRAME_B")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let metadata_epoch = optional_text(metadata, "EPOCH")?;
    let data = required_child(segment, "DATA")?;
    check_container(data, &["ATTITUDESTATE"])?;
    let state_element = required_child(data, "ATTITUDESTATE")?;
    let state = parse_attitude_element(state_element, metadata_epoch)?;
    Ok(Apm {
        version,
        creation_date,
        originator,
        object_name,
        object_id,
        center_name,
        ref_frame_a,
        ref_frame_b,
        time_system,
        epoch: state.epoch,
        quaternion: state.quaternion,
        rates: state.rates,
        extra: Vec::new(),
    })
}

pub fn parse_prm_xml(text: &str) -> Result<Prm, FormatError> {
    let root = parse_document(text)?;
    let (payload, kind) = root_payload(&root)?;
    if kind != "PRM" {
        return Err(FormatError::Xml { path: payload.path.clone(), message: "expected PRM payload".to_string() });
    }
    let version = version_value(&root, payload, kind)?;
    check_container(payload, &["HEADER", "BODY"])?;
    let header = required_child(payload, "HEADER")?;
    check_container(header, &["CREATION_DATE", "ORIGINATOR", "MESSAGE_ID"])?;
    let creation_date = required_text(header, "CREATION_DATE")?;
    let originator = required_text(header, "ORIGINATOR")?;
    let body = required_child(payload, "BODY")?;
    check_container(body, &["SEGMENT"])?;
    let segment = required_child(body, "SEGMENT")?;
    check_container(segment, &["METADATA", "DATA"])?;
    let metadata = required_child(segment, "METADATA")?;
    check_container(
        metadata,
        &["OBJECT_NAME", "OBJECT_ID", "CENTER_NAME", "REF_FRAME", "TIME_SYSTEM", "START_TIME", "STOP_TIME", "REQUEST_ID", "PRIORITY"],
    )?;
    let object_name = required_text(metadata, "OBJECT_NAME")?;
    let object_id = optional_text(metadata, "OBJECT_ID")?;
    let center_name = required_text(metadata, "CENTER_NAME")?;
    let ref_frame = required_text(metadata, "REF_FRAME")?;
    let time_system = required_text(metadata, "TIME_SYSTEM")?;
    let start_time = required_text(metadata, "START_TIME")?;
    let stop_time = required_text(metadata, "STOP_TIME")?;
    let request_id = optional_text(metadata, "REQUEST_ID")?;
    let priority = match child(metadata, "PRIORITY") {
        Some(element) => {
            let number = number_value(element)?;
            if number < 0.0 || number > 255.0 || number.fract() != 0.0 {
                return Err(FormatError::Xml { path: element.path.clone(), message: "expected an integer in 0..=255".to_string() });
            }
            Some(number as u32)
        }
        None => None,
    };
    let data = required_child(segment, "DATA")?;
    check_container(data, &["ATTITUDESTATE", "POINTINGSTATE"])?;
    let mut states = Vec::new();
    for state in data.children.iter().filter(|child| child.name == "ATTITUDESTATE" || child.name == "POINTINGSTATE") {
        states.push(parse_attitude_element(state, None)?);
    }
    if states.is_empty() {
        return Err(FormatError::Xml { path: data.path.clone(), message: "PRM has no pointing states".to_string() });
    }
    Ok(Prm {
        version,
        creation_date,
        originator,
        object_name,
        object_id,
        center_name,
        ref_frame,
        time_system,
        start_time,
        stop_time,
        request_id,
        priority,
        states,
        extra: Vec::new(),
    })
}

fn write_adm_xml(payload_name: &str, adm: &Aem) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n  <");
    out.push_str(payload_name);
    out.push_str(" version=\"");
    out.push_str(&escape_attribute(&adm.version));
    out.push_str("\">\n    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &adm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &adm.originator);
    out.push_str("    </header>\n    <body>\n");
    for segment in &adm.segments {
        out.push_str("      <segment>\n        <metadata>\n");
        push_leaf(&mut out, "          ", "OBJECT_NAME", &segment.object_name);
        if let Some(object_id) = &segment.object_id {
            push_leaf(&mut out, "          ", "OBJECT_ID", object_id);
        }
        push_leaf(&mut out, "          ", "CENTER_NAME", &segment.center_name);
        push_leaf(&mut out, "          ", "REF_FRAME_A", &segment.ref_frame_a);
        push_leaf(&mut out, "          ", "REF_FRAME_B", &segment.ref_frame_b);
        push_leaf(&mut out, "          ", "TIME_SYSTEM", &segment.time_system);
        push_leaf(&mut out, "          ", "START_TIME", &segment.start_time);
        push_leaf(&mut out, "          ", "STOP_TIME", &segment.stop_time);
        if let Some(interpolation) = &segment.interpolation {
            push_leaf(&mut out, "          ", "INTERPOLATION", interpolation);
        }
        if let Some(degree) = segment.interpolation_degree {
            push_leaf(&mut out, "          ", "INTERPOLATION_DEGREE", &degree.to_string());
        }
        out.push_str("        </metadata>\n        <data>\n");
        for state in &segment.states {
            push_attitude_state(&mut out, "          ", state);
        }
        out.push_str("        </data>\n      </segment>\n");
    }
    out.push_str("    </body>\n  </");
    out.push_str(payload_name);
    out.push_str(">\n</ndm>\n");
    out
}

pub fn write_aem_xml(aem: &Aem) -> String {
    write_adm_xml("aem", aem)
}

pub fn write_acm_xml(acm: &Aem) -> String {
    write_adm_xml("acm", acm)
}

pub fn write_apm_xml(apm: &Apm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n  <apm version=\"");
    out.push_str(&escape_attribute(&apm.version));
    out.push_str("\">\n    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &apm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &apm.originator);
    out.push_str("    </header>\n    <body>\n      <segment>\n        <metadata>\n");
    push_leaf(&mut out, "          ", "OBJECT_NAME", &apm.object_name);
    if let Some(object_id) = &apm.object_id {
        push_leaf(&mut out, "          ", "OBJECT_ID", object_id);
    }
    push_leaf(&mut out, "          ", "CENTER_NAME", &apm.center_name);
    push_leaf(&mut out, "          ", "REF_FRAME_A", &apm.ref_frame_a);
    push_leaf(&mut out, "          ", "REF_FRAME_B", &apm.ref_frame_b);
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &apm.time_system);
    out.push_str("        </metadata>\n        <data>\n");
    let state = AttitudeState { epoch: apm.epoch.clone(), quaternion: apm.quaternion, rates: apm.rates };
    push_attitude_state(&mut out, "          ", &state);
    out.push_str("        </data>\n      </segment>\n    </body>\n  </apm>\n</ndm>\n");
    out
}

pub fn write_prm_xml(prm: &Prm) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm>\n  <prm version=\"");
    out.push_str(&escape_attribute(&prm.version));
    out.push_str("\">\n    <header>\n");
    push_leaf(&mut out, "      ", "CREATION_DATE", &prm.creation_date);
    push_leaf(&mut out, "      ", "ORIGINATOR", &prm.originator);
    out.push_str("    </header>\n    <body>\n      <segment>\n        <metadata>\n");
    push_leaf(&mut out, "          ", "OBJECT_NAME", &prm.object_name);
    if let Some(object_id) = &prm.object_id {
        push_leaf(&mut out, "          ", "OBJECT_ID", object_id);
    }
    push_leaf(&mut out, "          ", "CENTER_NAME", &prm.center_name);
    push_leaf(&mut out, "          ", "REF_FRAME", &prm.ref_frame);
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &prm.time_system);
    push_leaf(&mut out, "          ", "START_TIME", &prm.start_time);
    push_leaf(&mut out, "          ", "STOP_TIME", &prm.stop_time);
    if let Some(request_id) = &prm.request_id {
        push_leaf(&mut out, "          ", "REQUEST_ID", request_id);
    }
    if let Some(priority) = prm.priority {
        push_leaf(&mut out, "          ", "PRIORITY", &priority.to_string());
    }
    out.push_str("        </metadata>\n        <data>\n");
    for state in &prm.states {
        push_attitude_state(&mut out, "          ", state);
    }
    out.push_str("        </data>\n      </segment>\n    </body>\n  </prm>\n</ndm>\n");
    out
}

pub fn parse_aem(text: &str) -> Result<Aem, FormatError> {
    parse_aem_xml(text)
}

pub fn write_aem(aem: &Aem) -> String {
    write_aem_xml(aem)
}

pub fn parse_acm(text: &str) -> Result<Aem, FormatError> {
    parse_acm_xml(text)
}

pub fn write_acm(acm: &Aem) -> String {
    write_acm_xml(acm)
}

pub fn parse_apm(text: &str) -> Result<Apm, FormatError> {
    parse_apm_xml(text)
}

pub fn write_apm(apm: &Apm) -> String {
    write_apm_xml(apm)
}

pub fn parse_prm(text: &str) -> Result<Prm, FormatError> {
    parse_prm_xml(text)
}

pub fn write_prm(prm: &Prm) -> String {
    write_prm_xml(prm)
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

/// Write an OPM in NDM/XML. Traced as `formats::ndm_xml::write_opm_xml`: whether a covariance is
/// written and the output bytes; never text or names.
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
    for field in opm.extra.iter().filter(|e| e.key == "REF_FRAME_EPOCH") {
        push_leaf(&mut out, "          ", &field.key, &field.value);
    }
    push_leaf(&mut out, "          ", "TIME_SYSTEM", &opm.time_system);
    out.push_str("        </metadata>\n        <data>\n          <stateVector>\n");
    push_leaf(&mut out, "            ", "EPOCH", &opm.state.epoch);
    for (key, value) in opm::COMPONENTS.into_iter().zip(opm.state.position.into_iter().chain(opm.state.velocity)) {
        push_number(&mut out, "            ", key, value);
    }
    out.push_str("          </stateVector>\n");
    if let Some(covariance) = &opm.covariance {
        out.push_str("          <covarianceMatrix>\n");
        for frame in opm.extra.iter().filter(|field| field.key == "COV_REF_FRAME") {
            push_leaf(&mut out, "            ", "COV_REF_FRAME", &frame.value);
        }
        for (row, column, value) in covariance_lower_triangle(&covariance.matrix) {
            push_number(&mut out, "            ", covariance_name(row, column), value);
        }
        out.push_str("          </covarianceMatrix>\n");
    }
    out.push_str("        </data>\n      </segment>\n    </body>\n  </opm>\n</ndm>\n");
    stkcraft_trace::function_result("formats::ndm_xml::write_opm_xml", || {
        stkcraft_trace::json!({
            "input": {"covariance": opm.covariance.is_some()},
            "output": {"bytes": out.len()},
            "error_class": Option::<&str>::None,
        })
    });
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

    const OPM: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ndm xmlns:xsi=\"urn:test\" xsi:schemaLocation=\"test\">\n  <opm id=\"OPM-ID\" version=\"2.0\">\n    <header>\n      <CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>\n      <ORIGINATOR>TEST &amp; CO</ORIGINATOR>\n    </header>\n    <body>\n      <segment>\n        <metadata>\n          <OBJECT_NAME>SAT&#45;A</OBJECT_NAME>\n          <OBJECT_ID>2026-001A</OBJECT_ID>\n          <CENTER_NAME>EARTH</CENTER_NAME>\n          <REF_FRAME>ICRF</REF_FRAME>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        </metadata>\n        <data>\n          <stateVector>\n            <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n            <X>7000.0</X><Y>10.0</Y><Z>20.0</Z>\n            <VX>0.1</VX><VY>7.5</VY><VZ>0.2</VZ>\n          </stateVector>\n          <covarianceMatrix>\n          </covarianceMatrix>\n        </data>\n      </segment>\n    </body>\n  </opm>\n</ndm>\n";

    fn complete_opm() -> String {
        let lines: String = COVARIANCE_NAMES
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let n = match i {
                    0 => 1.0,
                    1 => 0.1,
                    2 => 2.0,
                    _ => 0.0,
                };
                format!("            <{key}>{n}</{key}>\n")
            })
            .collect();
        OPM.replace("          </covarianceMatrix>", &format!("{lines}          </covarianceMatrix>"))
    }

    const OMM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <omm version=\"2.0\">\n    <header><CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE><ORIGINATOR>TEST</ORIGINATOR></header>\n    <body><segment>\n      <metadata>\n        <OBJECT_NAME>SAT-A</OBJECT_NAME>\n        <OBJECT_ID>2026-001A</OBJECT_ID>\n        <CENTER_NAME>EARTH</CENTER_NAME>\n        <REF_FRAME>TEME</REF_FRAME>\n        <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        <MEAN_ELEMENT_THEORY>SGP4</MEAN_ELEMENT_THEORY>\n      </metadata>\n      <data><meanElements>\n        <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n        <SEMI_MAJOR_AXIS>7000.0</SEMI_MAJOR_AXIS>\n        <ECCENTRICITY>0.001</ECCENTRICITY>\n        <INCLINATION>51.6</INCLINATION>\n        <RA_OF_ASC_NODE>100.0</RA_OF_ASC_NODE>\n        <ARG_OF_PERICENTER>90.0</ARG_OF_PERICENTER>\n        <MEAN_ANOMALY>270.0</MEAN_ANOMALY>\n        <GM>398600.4418</GM>\n        <MEAN_MOTION>15.5</MEAN_MOTION>\n      </meanElements></data>\n    </segment></body>\n  </omm>\n</ndm>\n";

    #[test]
    fn opm_xml_round_trip_and_determinism() {
        let opm = parse_opm_xml(&complete_opm()).unwrap();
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

    const COVARIANCE_NAMES: [&str; 21] = [
        "CX_X",
        "CY_X",
        "CY_Y",
        "CZ_X",
        "CZ_Y",
        "CZ_Z",
        "CX_DOT_X",
        "CX_DOT_Y",
        "CX_DOT_Z",
        "CX_DOT_X_DOT",
        "CY_DOT_X",
        "CY_DOT_Y",
        "CY_DOT_Z",
        "CY_DOT_X_DOT",
        "CY_DOT_Y_DOT",
        "CZ_DOT_X",
        "CZ_DOT_Y",
        "CZ_DOT_Z",
        "CZ_DOT_X_DOT",
        "CZ_DOT_Y_DOT",
        "CZ_DOT_Z_DOT",
    ];

    /// A full covariance (the n-th key holding n + 0.5) is written back as XML in key order and
    /// read back unchanged.
    #[test]
    fn opm_xml_writes_the_full_covariance_lower_triangle_in_order() {
        let lines: String =
            COVARIANCE_NAMES.iter().enumerate().map(|(index, name)| format!("            <{name}>{}.5</{name}>\n", index + 1)).collect();
        let text = OPM.replace("          </covarianceMatrix>", &format!("{lines}          </covarianceMatrix>"));
        let opm = parse_opm_xml(&text).unwrap();
        let covariance = opm.covariance.as_ref().unwrap();
        assert_eq!(covariance.get(5, 5), 21.5);
        assert_eq!(covariance.get(0, 5), 16.5);
        let written = write_opm_xml(&opm);
        let order: Vec<&str> = written
            .lines()
            .filter_map(|line| line.trim().strip_prefix('<'))
            .filter_map(|line| line.split('>').next())
            .filter(|tag| COVARIANCE_NAMES.contains(tag))
            .collect();
        assert_eq!(order, COVARIANCE_NAMES);
        assert!(written.contains("<CZ_DOT_Z_DOT>21.5</CZ_DOT_Z_DOT>"), "{written}");
        assert_eq!(parse_opm_xml(&written).unwrap(), opm);
    }

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn opm_xml_write_trace_records_counts_but_never_text() {
        let opm = parse_opm_xml(&complete_opm()).unwrap();
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let text = write_opm_xml(&opm);
        drop(guard);
        let records: Vec<_> =
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == "formats::ndm_xml::write_opm_xml").cloned().collect();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["input"]["covariance"], true);
        assert_eq!(records[0]["output"]["bytes"], text.len());
        assert!(!records[0].to_string().contains("SAT"));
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
        let unknown = complete_opm().replace("<OBJECT_NAME>SAT&#45;A</OBJECT_NAME>", "<OBJECT_NAME>SAT-A</OBJECT_NAME><BOGUS>1</BOGUS>");
        assert!(matches!(parse_opm_xml(&unknown), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/BOGUS")));
        let bad_number = complete_opm().replace("<X>7000.0</X>", "<X>NaN</X>");
        assert!(
            matches!(parse_opm_xml(&bad_number), Err(FormatError::Xml { path, .. }) if path.ends_with("/STATVECTOR/X") || path.ends_with("/STATEVECTOR/X"))
        );
        let missing = complete_opm().replace("<header>", "<header><BOGUS>1</BOGUS>");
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
        let missing = complete_opm().replace("<CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>", "");
        assert!(matches!(parse_opm_xml(&missing), Err(FormatError::Xml { path, .. }) if path.ends_with("/HEADER/CREATION_DATE")));
        let missing_state = complete_opm().replace("<X>7000.0</X>", "");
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

#[cfg(test)]
mod tdm_cdm_tests {
    use super::*;

    const TDM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <tdm version=\"2.0\">\n    <header>\n      <CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>\n      <ORIGINATOR>TEST</ORIGINATOR>\n    </header>\n    <body>\n      <segment>\n        <metadata>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n          <START_TIME>2026-01-01T00:00:00Z</START_TIME>\n          <STOP_TIME>2026-01-01T00:01:00Z</STOP_TIME>\n          <PARTICIPANT_1>GS</PARTICIPANT_1>\n          <PARTICIPANT_2>SAT-A</PARTICIPANT_2>\n          <MODE>SEQUENTIAL</MODE>\n          <PATH>1</PATH>\n        </metadata>\n        <data>\n          <observation>\n            <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n            <RANGE>1000.0</RANGE>\n            <ANGLE_1>0.5</ANGLE_1>\n            <SIGMA>0.1</SIGMA>\n          </observation>\n          <observation>\n            <EPOCH>2026-01-01T00:00:30Z</EPOCH>\n            <DOPPLER_INSTANTANEOUS>1.5</DOPPLER_INSTANTANEOUS>\n          </observation>\n        </data>\n      </segment>\n      <segment>\n        <metadata>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n          <START_TIME>2026-01-01T00:00:00Z</START_TIME>\n          <STOP_TIME>2026-01-01T00:02:00Z</STOP_TIME>\n          <PARTICIPANT_1>SAT-A</PARTICIPANT_1>\n        </metadata>\n        <data>\n          <observation><EPOCH>2026-01-01T00:00:00Z</EPOCH><RANGE_RATE>-0.25</RANGE_RATE></observation>\n        </data>\n      </segment>\n    </body>\n  </tdm>\n</ndm>\n";

    const CDM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <cdm version=\"1.0\">\n    <header>\n      <CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE>\n      <ORIGINATOR>TEST</ORIGINATOR>\n      <MESSAGE_FOR>TEST-USER</MESSAGE_FOR>\n    </header>\n    <body>\n      <segment>\n        <metadata>\n          <OBJECT1>SAT-A</OBJECT1>\n          <OBJECT2>SAT-B</OBJECT2>\n          <CENTER_NAME>EARTH</CENTER_NAME>\n          <REF_FRAME>ICRF</REF_FRAME>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n          <START_TIME>2026-01-01T00:00:00Z</START_TIME>\n          <STOP_TIME>2026-01-01T00:01:00Z</STOP_TIME>\n        </metadata>\n        <data>\n          <conjunction>\n            <MISS_DISTANCE>0.5</MISS_DISTANCE>\n            <RELATIVE_SPEED>12.0</RELATIVE_SPEED>\n            <COLLISION_PROBABILITY>0.001</COLLISION_PROBABILITY>\n            <COLLISION_PROBABILITY_METHOD>FOSTER-1992</COLLISION_PROBABILITY_METHOD>\n          </conjunction>\n        </data>\n      </segment>\n    </body>\n  </cdm>\n</ndm>\n";

    #[test]
    fn tdm_round_trip_and_determinism() {
        let tdm = parse_tdm_xml(TDM).unwrap();
        assert_eq!(tdm.segments.len(), 2);
        assert_eq!(tdm.segments[0].observations.len(), 2);
        assert_eq!(tdm.segments[0].observations[0].values.len(), 2);
        assert_eq!(tdm.segments[0].observations[0].values[0].kind, "RANGE");
        assert_eq!(tdm.segments[0].observations[0].values[0].value, 1000.0);
        assert_eq!(tdm.segments[0].observations[0].sigma, Some(0.1));
        assert_eq!(tdm.segments[0].participant_2.as_deref(), Some("SAT-A"));
        let text = write_tdm_xml(&tdm);
        assert_eq!(text, write_tdm_xml(&tdm));
        assert_eq!(parse_tdm_xml(&text).unwrap(), tdm);
        let direct = TDM.replace("<ndm>\n  <tdm", "<tdm").replace("</tdm>\n</ndm>", "</tdm>");
        let parsed = parse_tdm_xml(&direct).unwrap();
        assert_eq!(parsed.segments.len(), 2);
    }

    #[test]
    fn tdm_errors_report_paths() {
        let unknown = TDM.replace("<RANGE>1000.0</RANGE>", "<BOGUS>1000.0</BOGUS>");
        assert!(matches!(parse_tdm_xml(&unknown), Err(FormatError::Xml { path, .. }) if path.ends_with("/DATA/OBSERVATION/BOGUS")));
        let missing_epoch = TDM.replace("<EPOCH>2026-01-01T00:00:00Z</EPOCH>", "");
        assert!(matches!(parse_tdm_xml(&missing_epoch), Err(FormatError::Xml { path, .. }) if path.ends_with("/OBSERVATION/EPOCH")));
        let bad_value = TDM.replace("<RANGE>1000.0</RANGE>", "<RANGE>NaN</RANGE>");
        assert!(matches!(parse_tdm_xml(&bad_value), Err(FormatError::Xml { path, .. }) if path.ends_with("/OBSERVATION/RANGE")));
        let missing_time = TDM.replace("<TIME_SYSTEM>UTC</TIME_SYSTEM>", "");
        assert!(matches!(parse_tdm_xml(&missing_time), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/TIME_SYSTEM")));
    }

    #[test]
    fn cdm_round_trip_and_direct_conjunction_fields() {
        let cdm = parse_cdm_xml(CDM).unwrap();
        assert_eq!(cdm.object1, "SAT-A");
        assert_eq!(cdm.miss_distance_km, 0.5);
        assert_eq!(cdm.collision_probability, 0.001);
        assert_eq!(cdm.collision_probability_method.as_deref(), Some("FOSTER-1992"));
        let text = write_cdm_xml(&cdm);
        assert_eq!(text, write_cdm_xml(&cdm));
        assert_eq!(parse_cdm_xml(&text).unwrap(), cdm);
        let direct = CDM.replace("<conjunction>", "").replace("</conjunction>", "");
        let parsed = parse_cdm_xml(&direct).unwrap();
        assert_eq!(parsed.relative_speed_km_s, 12.0);
    }

    #[test]
    fn cdm_errors_report_paths_and_ranges() {
        let bad_probability =
            CDM.replace("<COLLISION_PROBABILITY>0.001</COLLISION_PROBABILITY>", "<COLLISION_PROBABILITY>1.5</COLLISION_PROBABILITY>");
        assert!(
            matches!(parse_cdm_xml(&bad_probability), Err(FormatError::Xml { path, .. }) if path.ends_with("/CONJUNCTION/COLLISION_PROBABILITY"))
        );
        let negative = CDM.replace("<MISS_DISTANCE>0.5</MISS_DISTANCE>", "<MISS_DISTANCE>-0.5</MISS_DISTANCE>");
        assert!(matches!(parse_cdm_xml(&negative), Err(FormatError::Xml { path, .. }) if path.ends_with("/CONJUNCTION/MISS_DISTANCE")));
        let missing = CDM.replace("<OBJECT2>SAT-B</OBJECT2>", "");
        assert!(matches!(parse_cdm_xml(&missing), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/OBJECT2")));
        let unknown = CDM.replace("<MISS_DISTANCE>0.5</MISS_DISTANCE>", "<MISS_DISTANCE>0.5</MISS_DISTANCE><BOGUS>1</BOGUS>");
        assert!(matches!(parse_cdm_xml(&unknown), Err(FormatError::Xml { path, .. }) if path.ends_with("/CONJUNCTION/BOGUS")));
    }

    #[test]
    fn tdm_cdm_limits_reuse_the_strict_parser() {
        assert!(matches!(parse_tdm_xml(&"x".repeat(MAX_XML_BYTES + 1)), Err(FormatError::TooLarge)));
        assert!(matches!(parse_cdm_xml(&"x".repeat(MAX_XML_BYTES + 1)), Err(FormatError::TooLarge)));
        let deep = "<?xml version=\"1.0\"?><a>".to_string() + &"<b>".repeat(MAX_XML_DEPTH + 2);
        assert!(matches!(parse_tdm_xml(&deep), Err(FormatError::Xml { .. })));
    }
}

#[cfg(test)]
mod adm_prm_tests {
    use super::*;

    const AEM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <aem version=\"2.0\">\n    <header><CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE><ORIGINATOR>TEST</ORIGINATOR></header>\n    <body>\n      <segment>\n        <metadata>\n          <OBJECT_NAME>SAT-A</OBJECT_NAME>\n          <OBJECT_ID>2026-001A</OBJECT_ID>\n          <CENTER_NAME>EARTH</CENTER_NAME>\n          <REF_FRAME_A>ICRF</REF_FRAME_A>\n          <REF_FRAME_B>SC_BODY</REF_FRAME_B>\n          <TIME_SYSTEM>UTC</TIME_SYSTEM>\n          <START_TIME>2026-01-01T00:00:00Z</START_TIME>\n          <STOP_TIME>2026-01-01T00:01:00Z</STOP_TIME>\n          <INTERPOLATION>LAGRANGE</INTERPOLATION>\n          <INTERPOLATION_DEGREE>3</INTERPOLATION_DEGREE>\n        </metadata>\n        <data>\n          <attitudeState>\n            <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n            <Q1>0.0</Q1><Q2>0.0</Q2><Q3>0.0</Q3><QC>1.0</QC>\n            <Q1_DOT>0.1</Q1_DOT><Q2_DOT>0.2</Q2_DOT><Q3_DOT>0.3</Q3_DOT><QC_DOT>0.4</QC_DOT>\n          </attitudeState>\n          <attitudeState>\n            <EPOCH>2026-01-01T00:00:30Z</EPOCH>\n            <Q1>0.0</Q1><Q2>0.0</Q2><Q3>0.0</Q3><QC>1.0</QC>\n          </attitudeState>\n        </data>\n      </segment>\n    </body>\n  </aem>\n</ndm>\n";

    const APM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <apm version=\"2.0\">\n    <header><CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE><ORIGINATOR>TEST</ORIGINATOR></header>\n    <body><segment>\n      <metadata>\n        <OBJECT_NAME>SAT-A</OBJECT_NAME>\n        <CENTER_NAME>EARTH</CENTER_NAME>\n        <REF_FRAME_A>ICRF</REF_FRAME_A>\n        <REF_FRAME_B>SC_BODY</REF_FRAME_B>\n        <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n      </metadata>\n      <data>\n        <attitudeState>\n          <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n          <Q1>0.0</Q1><Q2>0.0</Q2><Q3>0.0</Q3><QC>1.0</QC>\n        </attitudeState>\n      </data>\n    </segment></body>\n  </apm>\n</ndm>\n";

    const PRM: &str = "<?xml version=\"1.0\"?>\n<ndm>\n  <prm version=\"1.0\">\n    <header><CREATION_DATE>2026-01-01T00:00:00Z</CREATION_DATE><ORIGINATOR>TEST</ORIGINATOR></header>\n    <body><segment>\n      <metadata>\n        <OBJECT_NAME>SAT-A</OBJECT_NAME>\n        <CENTER_NAME>EARTH</CENTER_NAME>\n        <REF_FRAME>ICRF</REF_FRAME>\n        <TIME_SYSTEM>UTC</TIME_SYSTEM>\n        <START_TIME>2026-01-01T00:00:00Z</START_TIME>\n        <STOP_TIME>2026-01-01T00:01:00Z</STOP_TIME>\n        <REQUEST_ID>REQ-1</REQUEST_ID>\n        <PRIORITY>7</PRIORITY>\n      </metadata>\n      <data>\n        <pointingState>\n          <EPOCH>2026-01-01T00:00:00Z</EPOCH>\n          <Q1>0.0</Q1><Q2>0.0</Q2><Q3>0.0</Q3><QC>1.0</QC>\n        </pointingState>\n        <attitudeState>\n          <EPOCH>2026-01-01T00:00:30Z</EPOCH>\n          <Q1>0.0</Q1><Q2>0.0</Q2><Q3>0.0</Q3><QC>1.0</QC>\n        </attitudeState>\n      </data>\n    </segment></body>\n  </prm>\n</ndm>\n";

    #[test]
    fn aem_and_acm_round_trip() {
        let aem = parse_aem_xml(AEM).unwrap();
        assert_eq!(aem.segments.len(), 1);
        assert_eq!(aem.segments[0].states.len(), 2);
        assert_eq!(aem.segments[0].states[0].rates, Some([0.1, 0.2, 0.3, 0.4]));
        assert!(aem.segments[0].states[1].rates.is_none());
        assert_eq!(aem.segments[0].interpolation_degree, Some(3));
        let text = write_aem_xml(&aem);
        assert_eq!(text, write_aem_xml(&aem));
        assert_eq!(parse_aem_xml(&text).unwrap(), aem);

        let acm_text = AEM.replacen("<aem", "<acm", 1).replacen("</aem>", "</acm>", 1);
        let acm = parse_acm_xml(&acm_text).unwrap();
        assert_eq!(parse_acm_xml(&write_acm_xml(&acm)).unwrap(), acm);
    }

    #[test]
    fn apm_round_trip_with_metadata_epoch() {
        let apm = parse_apm_xml(APM).unwrap();
        assert_eq!(apm.object_name, "SAT-A");
        assert_eq!(apm.epoch, "2026-01-01T00:00:00Z");
        assert_eq!(apm.quaternion, [0.0, 0.0, 0.0, 1.0]);
        assert!(apm.rates.is_none());
        let text = write_apm_xml(&apm);
        assert_eq!(parse_apm_xml(&text).unwrap(), apm);
    }

    #[test]
    fn prm_round_trip_with_pointing_state() {
        let prm = parse_prm_xml(PRM).unwrap();
        assert_eq!(prm.request_id.as_deref(), Some("REQ-1"));
        assert_eq!(prm.priority, Some(7));
        assert_eq!(prm.states.len(), 2);
        let text = write_prm_xml(&prm);
        assert_eq!(text, write_prm_xml(&prm));
        assert_eq!(parse_prm_xml(&text).unwrap(), prm);
    }

    #[test]
    fn adm_prm_errors_report_paths() {
        let unknown = AEM.replace("<OBJECT_NAME>SAT-A</OBJECT_NAME>", "<OBJECT_NAME>SAT-A</OBJECT_NAME><BOGUS>1</BOGUS>");
        assert!(matches!(parse_aem_xml(&unknown), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/BOGUS")));
        let missing_q = AEM.replace("<QC>1.0</QC>", "");
        assert!(matches!(parse_aem_xml(&missing_q), Err(FormatError::Xml { path, .. }) if path.ends_with("/ATTITUDESTATE/QC")));
        let partial_rates = AEM.replace("<Q2_DOT>0.2</Q2_DOT>", "");
        assert!(matches!(parse_aem_xml(&partial_rates), Err(FormatError::Xml { path, .. }) if path.ends_with("/ATTITUDESTATE/Q2_DOT")));
        let bad_degree = AEM.replace("<INTERPOLATION_DEGREE>3</INTERPOLATION_DEGREE>", "<INTERPOLATION_DEGREE>7.5</INTERPOLATION_DEGREE>");
        assert!(matches!(parse_aem_xml(&bad_degree), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/INTERPOLATION_DEGREE")));
        let bad_priority = PRM.replace("<PRIORITY>7</PRIORITY>", "<PRIORITY>300</PRIORITY>");
        assert!(matches!(parse_prm_xml(&bad_priority), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/PRIORITY")));
        let missing_object = APM.replace("<OBJECT_NAME>SAT-A</OBJECT_NAME>", "");
        assert!(matches!(parse_apm_xml(&missing_object), Err(FormatError::Xml { path, .. }) if path.ends_with("/METADATA/OBJECT_NAME")));
    }

    #[test]
    fn root_and_limits_are_reused() {
        let direct = AEM.replace("<ndm>\n  <aem", "<aem").replace("</aem>\n</ndm>", "</aem>");
        assert!(parse_aem_xml(&direct).is_ok());
        assert!(matches!(parse_aem_xml(&"x".repeat(MAX_XML_BYTES + 1)), Err(FormatError::TooLarge)));
        let deep = "<?xml version=\"1.0\"?><a>".to_string() + &"<b>".repeat(MAX_XML_DEPTH + 2);
        assert!(matches!(parse_prm_xml(&deep), Err(FormatError::Xml { .. })));
    }
}
