// SPDX-License-Identifier: Apache-2.0

//! Strict parsing for the stable host-facing command interface.

use crate::constants;
use neutral_core::StructuralLimits;
use std::ffi::{OsStr, OsString};

/// One supported host operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandKind {
    /// Compile source into an encoded artifact.
    Compile,
    /// Validate source without authoritative output.
    Validate,
    /// Format valid source into canonical source bytes.
    Format,
    /// Capture one complete explicitly identified v1 project source set.
    CaptureProject,
}

/// Exact optional vocabulary bundle and immutable lock arguments.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VocabularyOptions {
    /// Explicit bundle input path.
    pub bundle: Option<OsString>,
    /// Expected logical identity.
    pub identity: Option<String>,
    /// Expected release version.
    pub version: Option<String>,
    /// Expected bundle encoding version.
    pub encoding_version: Option<String>,
    /// Expected logical schema version.
    pub schema_version: Option<String>,
    /// Expected exact content digest text.
    pub digest: Option<String>,
    /// Required structural features.
    pub features: Vec<String>,
}

impl VocabularyOptions {
    /// Returns whether no vocabulary capture argument was supplied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bundle.is_none()
            && self.identity.is_none()
            && self.version.is_none()
            && self.encoding_version.is_none()
            && self.schema_version.is_none()
            && self.digest.is_none()
            && self.features.is_empty()
    }

    /// Verifies that every required captured vocabulary lock argument exists.
    pub fn validate(&self) -> Result<(), String> {
        if self.is_empty()
            || self.bundle.is_some()
                && self.identity.is_some()
                && self.version.is_some()
                && self.encoding_version.is_some()
                && self.schema_version.is_some()
                && self.digest.is_some()
        {
            Ok(())
        } else {
            Err("vocabulary capture requires bundle, identity, version, encoding, schema, and digest"
                .to_owned())
        }
    }
}

/// Fully parsed explicit command policy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandOptions {
    /// Selected host operation.
    pub kind: CommandKind,
    /// Explicit source path or standard-input sentinel.
    pub input: OsString,
    /// Explicit output path or standard-output sentinel.
    pub output: Option<OsString>,
    /// Whether an existing regular output may be atomically replaced.
    pub overwrite: bool,
    /// Whether cancellation is requested before capture starts.
    pub cancel_before_start: bool,
    /// Logical source ID required by project capture.
    pub source_id: Option<String>,
    /// Qualified logical module ID required by project capture.
    pub module_id: Option<String>,
    /// Optional non-semantic project correlation key.
    pub project_key: Option<String>,
    /// Effective deterministic structural limits.
    pub limits: StructuralLimits,
    /// Optional exact captured vocabulary policy.
    pub vocabulary: VocabularyOptions,
}

/// A non-executing command parser outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParseOutcome {
    /// Render general or command-specific help.
    Help(&'static str),
    /// Render the package version.
    Version,
    /// Render the public language-profile and capability catalogue.
    Profiles,
    /// Execute one fully parsed command.
    Execute(Box<CommandOptions>),
}

/// Mutable numeric limit values while parsing command arguments.
struct LimitValues {
    /// Maximum source bytes.
    source_bytes: u64,
    /// Maximum diagnostics.
    diagnostics: u32,
    /// Maximum decoded string bytes.
    string_bytes: u64,
    /// Maximum exact-number digits.
    numeric_digits: u64,
    /// Maximum exact-number scale.
    numeric_scale: u64,
    /// Maximum declarations.
    declarations: u64,
    /// Maximum fields.
    record_fields: u64,
    /// Maximum nesting depth.
    nesting_depth: u64,
    /// Maximum list items.
    list_items: u64,
    /// Maximum traversal nodes.
    traversal_nodes: u64,
}

impl Default for LimitValues {
    /// Returns the reviewed bounded CLI defaults.
    fn default() -> Self {
        Self {
            source_bytes: constants::DEFAULT_SOURCE_BYTES,
            diagnostics: constants::DEFAULT_DIAGNOSTICS,
            string_bytes: constants::DEFAULT_STRING_BYTES,
            numeric_digits: constants::DEFAULT_NUMERIC_DIGITS,
            numeric_scale: constants::DEFAULT_NUMERIC_SCALE,
            declarations: constants::DEFAULT_DECLARATIONS,
            record_fields: constants::DEFAULT_RECORD_FIELDS,
            nesting_depth: constants::DEFAULT_NESTING_DEPTH,
            list_items: constants::DEFAULT_LIST_ITEMS,
            traversal_nodes: constants::DEFAULT_TRAVERSAL_NODES,
        }
    }
}

impl LimitValues {
    /// Constructs the checked shared structural limit contract.
    fn build(&self) -> Result<StructuralLimits, String> {
        StructuralLimits::new(self.source_bytes, self.diagnostics)
            .and_then(|limits| limits.with_string_bytes(self.string_bytes))
            .and_then(|limits| limits.with_numeric_digits(self.numeric_digits))
            .and_then(|limits| limits.with_numeric_scale(self.numeric_scale))
            .and_then(|limits| limits.with_declarations(self.declarations))
            .and_then(|limits| limits.with_record_fields(self.record_fields))
            .and_then(|limits| limits.with_nesting_depth(self.nesting_depth))
            .and_then(|limits| limits.with_list_items(self.list_items))
            .and_then(|limits| limits.with_traversal_nodes(self.traversal_nodes))
            .map_err(|_| "every limit must be greater than zero".to_owned())
    }
}

/// Parses command arguments without performing filesystem or process effects.
pub fn parse(
    arguments: impl IntoIterator<Item = impl Into<OsString>>,
) -> Result<ParseOutcome, String> {
    let arguments: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
    let Some(first) = arguments.first() else {
        return Err(format!(
            "a command is required; usage: {}",
            constants::USAGE
        ));
    };
    if first == constants::HELP {
        return Ok(ParseOutcome::Help(constants::USAGE));
    }
    if first == constants::VERSION {
        return Ok(ParseOutcome::Version);
    }
    if first == constants::PROFILES {
        return if arguments.len() == 1 {
            Ok(ParseOutcome::Profiles)
        } else {
            Err(format!(
                "profiles accepts no options; usage: {}",
                constants::USAGE
            ))
        };
    }
    let first = first.to_str().ok_or("command must be valid UTF-8")?;
    let (kind, usage) = command_kind(first)?;
    if arguments
        .get(1)
        .is_some_and(|value| value == constants::HELP)
    {
        return Ok(ParseOutcome::Help(usage));
    }
    parse_command_arguments(&arguments, kind, usage)
}

/// Parses options and positional input for one already selected command.
#[allow(
    clippy::too_many_lines,
    reason = "the closed CLI option table is kept in one auditable match"
)]
fn parse_command_arguments(
    arguments: &[OsString],
    kind: CommandKind,
    usage: &'static str,
) -> Result<ParseOutcome, String> {
    let mut input = None;
    let mut output = None;
    let mut overwrite = false;
    let mut cancel_before_start = false;
    let mut source_id = None;
    let mut module_id = None;
    let mut project_key = None;
    let mut limits = LimitValues::default();
    let mut vocabulary = VocabularyOptions::default();
    let mut index = 1;
    while index < arguments.len() {
        let argument = &arguments[index];
        let option = argument.to_str().unwrap_or_default();
        match option {
            "--" => {
                for source in &arguments[index + 1..] {
                    set_once(&mut input, source.clone(), "source")?;
                }
                break;
            }
            constants::OVERWRITE => overwrite = true,
            constants::CANCEL_BEFORE_START => cancel_before_start = true,
            constants::SOURCE_ID => set_once(
                &mut source_id,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::MODULE_ID => set_once(
                &mut module_id,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::PROJECT_KEY => set_once(
                &mut project_key,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::OUTPUT => set_once(
                &mut output,
                next_argument(arguments, &mut index, option)?.to_owned(),
                option,
            )?,
            constants::VOCABULARY_BUNDLE => set_once(
                &mut vocabulary.bundle,
                next_argument(arguments, &mut index, option)?.to_owned(),
                option,
            )?,
            constants::VOCABULARY_IDENTITY => set_once(
                &mut vocabulary.identity,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::VOCABULARY_VERSION => set_once(
                &mut vocabulary.version,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::VOCABULARY_ENCODING => set_once(
                &mut vocabulary.encoding_version,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::VOCABULARY_SCHEMA => set_once(
                &mut vocabulary.schema_version,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::VOCABULARY_DIGEST => set_once(
                &mut vocabulary.digest,
                next_value(arguments, &mut index, option)?,
                option,
            )?,
            constants::VOCABULARY_FEATURE => vocabulary
                .features
                .push(next_value(arguments, &mut index, option)?),
            constants::MAX_SOURCE_BYTES => {
                limits.source_bytes = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_DIAGNOSTICS => {
                limits.diagnostics = parse_u32(arguments, &mut index, option)?;
            }
            constants::MAX_STRING_BYTES => {
                limits.string_bytes = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_NUMERIC_DIGITS => {
                limits.numeric_digits = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_NUMERIC_SCALE => {
                limits.numeric_scale = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_DECLARATIONS => {
                limits.declarations = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_RECORD_FIELDS => {
                limits.record_fields = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_NESTING_DEPTH => {
                limits.nesting_depth = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_LIST_ITEMS => {
                limits.list_items = parse_u64(arguments, &mut index, option)?;
            }
            constants::MAX_TRAVERSAL_NODES => {
                limits.traversal_nodes = parse_u64(arguments, &mut index, option)?;
            }
            _ if argument.as_encoded_bytes().starts_with(b"-")
                && argument != constants::STANDARD_STREAM =>
            {
                let value = argument.to_str().unwrap_or("<non-UTF-8>");
                return Err(format!("unknown option: {value}; usage: {usage}"));
            }
            _ => set_once(&mut input, argument.clone(), "source")?,
        }
        index += 1;
    }
    vocabulary.validate()?;
    validate_output_policy(kind, output.as_deref(), overwrite, usage)?;
    validate_project_policy(
        kind,
        source_id.as_deref(),
        module_id.as_deref(),
        project_key.as_deref(),
        usage,
    )?;
    let input = input.ok_or_else(|| format!("source is required; usage: {usage}"))?;
    validate_standard_inputs(&input, &vocabulary)?;
    Ok(ParseOutcome::Execute(Box::new(CommandOptions {
        kind,
        input,
        output,
        overwrite,
        cancel_before_start,
        source_id,
        module_id,
        project_key,
        limits: limits.build()?,
        vocabulary,
    })))
}

/// Prevents two captured inputs from competing for the same standard stream.
fn validate_standard_inputs(input: &OsStr, vocabulary: &VocabularyOptions) -> Result<(), String> {
    if input == constants::STANDARD_STREAM
        && vocabulary.bundle.as_deref() == Some(OsStr::new(constants::STANDARD_STREAM))
    {
        Err("source and vocabulary bundle cannot both use standard input".to_owned())
    } else {
        Ok(())
    }
}

/// Resolves one stable command spelling and its usage.
fn command_kind(value: &str) -> Result<(CommandKind, &'static str), String> {
    match value {
        constants::COMPILE => Ok((CommandKind::Compile, constants::COMPILE_USAGE)),
        constants::VALIDATE => Ok((CommandKind::Validate, constants::VALIDATE_USAGE)),
        constants::FORMAT => Ok((CommandKind::Format, constants::FORMAT_USAGE)),
        constants::CAPTURE_PROJECT => Ok((
            CommandKind::CaptureProject,
            constants::CAPTURE_PROJECT_USAGE,
        )),
        _ => Err(format!(
            "unknown command: {value}; usage: {}",
            constants::USAGE
        )),
    }
}

/// Validates command-specific destination and replacement policy.
fn validate_output_policy(
    kind: CommandKind,
    output: Option<&OsStr>,
    overwrite: bool,
    usage: &str,
) -> Result<(), String> {
    match kind {
        CommandKind::Compile | CommandKind::Format if output.is_none() => {
            Err(format!("output is required; usage: {usage}"))
        }
        CommandKind::Validate | CommandKind::CaptureProject if output.is_some() || overwrite => {
            Err(format!("command produces no output; usage: {usage}"))
        }
        CommandKind::Compile | CommandKind::Format
            if output == Some(OsStr::new(constants::STANDARD_STREAM)) && overwrite =>
        {
            Err(format!(
                "overwrite is invalid for standard output; usage: {usage}"
            ))
        }
        _ => Ok(()),
    }
}

/// Requires logical project IDs only for the project-capture command.
fn validate_project_policy(
    kind: CommandKind,
    source_id: Option<&str>,
    module_id: Option<&str>,
    project_key: Option<&str>,
    usage: &str,
) -> Result<(), String> {
    if kind == CommandKind::CaptureProject {
        if source_id.is_none() || module_id.is_none() {
            return Err(format!(
                "capture-project requires source-id and module-id; usage: {usage}"
            ));
        }
    } else if source_id.is_some() || module_id.is_some() || project_key.is_some() {
        return Err(format!(
            "project identity options require capture-project; usage: {usage}"
        ));
    }
    Ok(())
}

/// Borrows a required native argument value and advances the parser cursor.
fn next_argument<'a>(
    arguments: &'a [OsString],
    index: &mut usize,
    option: &str,
) -> Result<&'a OsStr, String> {
    *index += 1;
    arguments
        .get(*index)
        .filter(|value| !value.is_empty())
        .map(OsString::as_os_str)
        .ok_or_else(|| format!("{option} requires a value"))
}

/// Returns a required UTF-8 option value for language metadata or a numeric limit.
fn next_value(arguments: &[OsString], index: &mut usize, option: &str) -> Result<String, String> {
    next_argument(arguments, index, option)?
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{option} requires valid UTF-8"))
}

/// Sets one non-repeatable argument exactly once.
fn set_once<T>(target: &mut Option<T>, value: T, option: &str) -> Result<(), String> {
    if target.replace(value).is_some() {
        Err(format!("{option} may be supplied only once"))
    } else {
        Ok(())
    }
}

/// Parses one required positive unsigned 64-bit option value.
fn parse_u64(arguments: &[OsString], index: &mut usize, option: &str) -> Result<u64, String> {
    next_value(arguments, index, option)?
        .parse::<u64>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| format!("{option} requires a positive integer"))
}

/// Parses one required positive unsigned 32-bit option value.
fn parse_u32(arguments: &[OsString], index: &mut usize, option: &str) -> Result<u32, String> {
    next_value(arguments, index, option)?
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| format!("{option} requires a positive integer"))
}

#[cfg(test)]
#[path = "../tests/command/mod.rs"]
mod tests;
