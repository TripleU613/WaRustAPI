//! Repository automation in Rust only (docs/design/README.md sections 2.2, 2.4, 6.1).
//!
//! Commands:
//! * `proto-gen`   — regenerate committed protobuf Rust code with protox + prost-build.
//! * `proto-check` — regenerate into a temporary directory and fail on any diff.
//! * `dependency-audit` — inspect the resolved graph and write a report.
//! * `reference-manifest <apk>` — extract pinned-reference facts from an APK.
//! * `apk-strings <apk>` — dump all dex string constants (with optional filter).
//! * `apk-tokens <apk>` — recover the binary-node token dictionary from bytecode.
//! * `apk-xref <apk> --anchor <s>…` — find classes/methods referencing string constants.
//! * `apk-callers <apk> --class <c> --method <m>` — find callers of a method.
//! * `apk-field-refs <apk> --class <c> --field <f> --type <t>` — exact field access sites.
//! * `apk-virtual-overrides <apk> --class <c> --method <m> --signature <s>` — exact superclass override census.
//! * `apk-smali <apk> --class <filter>` — dump Dalvik instructions for matching classes.
//! * `apk-registration-token <apk> …` — derive the comparison build's code-request token.
//! * `apk-token-material --from-dir <dir> --logo-from <apk> --out <zip> [--verify-config <json>]` — assemble token material archive.
//! * `apk-research-bundle <apk> --output <dir> [--check]` — compact media-free code snapshot.
//! * `apk-coverage [--check]` — retained-evidence coverage across releases and Rust files.

// A command-line tool talks to its operator through stdout/stderr.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod apk_files;
mod axml;
mod bundle;
mod coverage;
mod deps;
mod dex;
mod java_oracle;
mod jid_map;
mod manifest;
mod mex;
mod native;
mod proto;
mod registration_token;
mod retained_descriptor;
mod token_arrays;
mod token_material_archive;
mod translation_index;
mod vectors;
mod xref;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "whatsapp-api repository tasks")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args)]
struct TranslationArgs {
    /// Decode and checksum every translation column.
    #[arg(long)]
    audit_streams: bool,
    /// Verify complete packs and include direct plain or default plural text.
    #[arg(long)]
    decode_text: bool,
    /// Include compiled array inventory and selected localized lists.
    #[arg(long, requires = "locale")]
    arrays: bool,
    /// Inspect default or night colors and dimensions with their alias paths.
    #[arg(long, requires = "decode_text")]
    display_values: bool,
    /// Include terminal Android value types and raw 32-bit data.
    #[arg(long, requires = "display_values")]
    display_records: bool,
    /// Match color selectors against comma-separated hex state IDs or none.
    #[arg(long, requires = "display_records")]
    selector_states: Option<String>,
    /// Resolve via app, activity:CLASS or a hexadecimal style ID.
    #[arg(long, requires_all=["selector_states","screen_dp"])]
    selector_theme: Option<String>,
    /// Inspect activity theme assignments and selected style chains.
    #[arg(long, requires = "screen_dp")]
    activity_themes: bool,
    /// Inspect explicit android:theme scopes across compiled layouts.
    #[arg(long, requires = "decode_text")]
    layout_themes: bool,
    /// Apply view overrides by hex layout ID and zero-based start tag index.
    #[arg(long, requires = "selector_theme")]
    view_theme: Option<String>,
    /// Requested density in dots per inch.
    #[arg(long,requires="screen_dp",value_parser=clap::value_parser!(u16).range(1..=65533))]
    density_dpi: Option<u16>,
    /// Android API level for version-specific resources.
    #[arg(long,requires="screen_dp",value_parser=clap::value_parser!(u16).range(1..))]
    sdk: Option<u16>,
    /// Select display resources by WIDTHxHEIGHT or WIDTHxHEIGHTxSMALLEST in dp.
    #[arg(long, requires = "display_values")]
    screen_dp: Option<
        whatsapp_api::model::voice_segments::duration::translations::defaults::screen::Screen,
    >,
    /// Inspect a global string pool index with its inline spans.
    #[arg(long, requires = "decode_text")]
    styled_pool: Option<u32>,
    /// Resolve `language[-Script][-REGION]` against pack parents and compiled resources.
    #[arg(long, requires = "decode_text")]
    locale: Option<String>,
    /// Preview the channel status introduction and its local primary result.
    #[arg(long, requires = "locale")]
    channel_intro: bool,
    /// Resolve a JSON array of call-grid order inputs to localized Wave items.
    #[arg(long, requires = "locale")]
    call_wave: Option<PathBuf>,
    /// Preview status privacy options from dynamic or a signed configuration value.
    #[arg(long,requires_all=["locale","screen_dp"],allow_negative_numbers=true)]
    status_privacy: Option<String>,
    /// True dynamic privacy predicates, comma-separated, or none.
    #[arg(long, requires = "status_privacy")]
    privacy_flags: Option<String>,
    /// Synthetic saved-list handles in callback order, e.g. 1,2,1.
    #[arg(long, requires = "privacy_flags", value_delimiter = ',')]
    privacy_lists: Vec<u32>,
    /// JSON with state and synthetic list fields keyed by handle.
    #[arg(long, requires = "privacy_lists")]
    privacy_bindings: Option<PathBuf>,
    /// Include night-mode resources in compiled selection.
    #[arg(long, requires = "locale")]
    night: bool,
    /// Select a plural category instead of the default other form.
    #[arg(long, requires = "decode_text", value_parser = ["other","zero","one","two","few","many"])]
    category: Option<String>,
    /// Pick a plural template by signed integer without formatting its placeholders.
    #[arg(
        long,
        requires = "locale",
        conflicts_with = "category",
        allow_negative_numbers = true
    )]
    count: Option<i32>,
    /// Preserve visible fractional digits when picking a plural template.
    #[arg(long, requires = "locale", conflicts_with_all = ["category", "count"], allow_negative_numbers = true)]
    decimal: Option<String>,
    /// Render the selected template using a local JSON argument file.
    #[arg(long, requires = "locale")]
    format_json: Option<PathBuf>,
    apk: PathBuf,
    #[arg(long, default_value = "0x7f125273")]
    id: String,
}

#[derive(Subcommand)]
enum Cmd {
    /// Export a bounded, media-free research snapshot of the pinned comparison APK.
    ApkResearchBundle {
        apk: PathBuf,
        /// New directory for the bundle, or existing directory with --check.
        #[arg(long)]
        output: PathBuf,
        /// Recompute and compare without changing any files.
        #[arg(long)]
        check: bool,
        /// Hash-pinned JSON topic/class/method/Rust-file mapping for another release.
        #[arg(long)]
        recipe: Option<PathBuf>,
    },
    /// Inspect compressed translation metadata for a hexadecimal Android string or plural ID (requires xz).
    ApkTranslationIndex(Box<TranslationArgs>),
    #[cfg(feature = "photo-render")]
    /// Inspect Camera1 exposure and lens tags as JSON without reading pixels.
    ApkPhotoExif { jpeg: PathBuf },
    #[cfg(feature = "photo-render")]
    /// Process a camera JPEG with EXIF rotation and emit JPEG on stdout.
    ApkCaptureJpeg {
        jpeg: PathBuf,
        #[arg(long,num_args=2,value_names=["WIDTH","HEIGHT"])]
        target: Option<Vec<u16>>,
        #[arg(long, requires = "target")]
        sample: bool,
        #[arg(long)]
        mirror: bool,
    },
    #[cfg(feature = "photo-render")]
    /// Render a packed RGB24 camera preview to JPEG on stdout.
    ApkPhotoJpeg {
        rgb: PathBuf,
        width: u16,
        height: u16,
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        degrees: i32,
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        mode: i32,
        #[arg(long)]
        mirror: bool,
        #[arg(long, allow_hyphen_values = true)]
        copy_status: Option<i32>,
        /// Target aspect dimensions for an S8k center crop.
        #[arg(long,num_args=2,value_names=["WIDTH","HEIGHT"])]
        crop: Option<Vec<u16>>,
    },
    /// Preview Android call screen orientation requests from a JSON sample array or foldable trace.
    ApkCallOrientation { samples: PathBuf },
    /// Index SHA-256 of every uncompressed APK file, without extracting contents.
    ApkFileIndex { apk: PathBuf },
    /// Quickly compare cached whole-APK file indexes; report changed paths and hashes.
    ApkFileDiff { old: PathBuf, new: PathBuf },
    /// Compare checksum-verified cached topic files without rescanning either APK.
    ApkResearchDiff { old: PathBuf, new: PathBuf },
    /// Report which releases and Rust files the committed research bundles
    /// cover (no APK needed); writes apk-coverage.json and apk-progress.md in docs/protocol.
    /// Generate fixture vectors from the independent desktop Java protobuf
    /// oracles (docs/protocol/*Oracle.java); needs `java` and the pinned
    /// protobuf-javalite 4.36.1 JAR plus the compiled oracle classes.
    JavaOracle {
        #[arg(value_enum)]
        oracle: java_oracle::Oracle,
        /// JAR and compiled-class directory, joined like a Java classpath.
        #[arg(long)]
        classpath: String,
        /// Output JSON path (compare with the committed fixture using cmp).
        #[arg(long)]
        output: PathBuf,
    },
    /// Print the pinned 37.71 native fingerprint protobuf-c schema (static ELF read).
    NativeSchema {
        /// Reconstructed libwhatsappmerged.so (kept outside the repository).
        #[arg(long)]
        library: PathBuf,
    },
    /// Write (or --check) the pinned 37.71 KEM JNI/ML-KEM llvm-objdump traces.
    NativeKemTrace {
        /// Directory holding reconstructed libwhatsapp.so and libwhatsappmerged.so.
        libraries: PathBuf,
        /// Trace directory, e.g. docs/protocol/native-kem-2.26.37.71.
        output: PathBuf,
        #[arg(long)]
        check: bool,
    },
    /// Run the ARM64 decoder probe under QEMU in a network-isolated bwrap rootfs.
    NativeQemuCheck {
        #[arg(long)]
        rootfs: PathBuf,
        #[arg(long, value_enum, default_value = "decoder-init")]
        check: native::QemuCheck,
        /// Wall-clock limit, 1..=600 seconds.
        #[arg(long, default_value_t = 30)]
        timeout_seconds: u64,
    },
    /// Regenerate (or --check) the independent synthetic hybrid-KDF or Signal
    /// wire vectors under docs/protocol from hmac/sha2 primitives.
    ResearchVectors {
        #[arg(value_enum)]
        set: vectors::Set,
        /// Fail if the committed file differs instead of writing it.
        #[arg(long)]
        check: bool,
    },
    ApkCoverage {
        /// Fail if the committed report is stale instead of writing it.
        #[arg(long)]
        check: bool,
    },
    /// Locate renamed topic methods by checked exact-string anchor intersection.
    ApkResearchRemap {
        apk: PathBuf,
        #[arg(long)]
        recipe: PathBuf,
        /// Write a proposed hash-pinned recipe only when all topics are unique.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Regenerate protobuf Rust code into crates/whatsapp-api/src/proto.
    ProtoGen,
    /// Verify committed protobuf Rust code is up to date.
    ProtoCheck,
    /// Audit the resolved dependency graph and write docs/protocol/dependency-report.md.
    DependencyAudit {
        /// Fail if a denied crate is present in the release graph.
        #[arg(long, default_value_t = true)]
        strict: bool,
    },
    /// Dump the dex string tables of an APK (static protocol reconnaissance).
    ApkStrings {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Only print strings containing any of these substrings.
        #[arg(long = "contains")]
        contains: Vec<String>,
    },
    /// Recover the binary-node token dictionary from an APK's dex bytecode.
    ApkTokens {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Compare against a committed token fixture and fail on mismatch.
        #[arg(long)]
        check: Option<PathBuf>,
    },
    /// Export selected persisted MEX query IDs as a bounded release-diffable JSON file.
    ApkMexQueries {
        apk: PathBuf,
        /// Exact operation names; no all-operation/bulk export.
        #[arg(long = "operation", required = true)]
        operations: Vec<String>,
        /// Build configuration namespace used by the APK request.
        #[arg(long, default_value = "whatsapp-android-mex")]
        namespace: String,
        /// Compare the complete export, including provenance, without writing.
        #[arg(long)]
        check: Option<PathBuf>,
    },
    /// Inspect the Rust group MEX node offline; does not open an account or queue an action.
    MexGroupPreview {
        #[arg(long)]
        queries: PathBuf,
        /// Synthetic group JID recommended: output contains the supplied value.
        #[arg(long)]
        chat: String,
        /// Explicit IQ ID; this command never creates a live reservation.
        #[arg(long)]
        id: String,
        /// Exact APK query context (for example INTERACTIVE or NEW_SUBJECT).
        #[arg(long, default_value = "INTERACTIVE")]
        context: String,
    },
    /// Inspect one MEX role string offline using the actual Rust converter.
    MexRoleInspect {
        /// Server enum string; omission exercises the missing-value fallback.
        #[arg(long)]
        value: Option<String>,
    },
    /// Validate a strict APK member-primary address offline, without echoing it.
    MexParticipantAddressInspect {
        /// Private JID; output contains only the recognized subtype.
        #[arg(long, allow_hyphen_values = true)]
        value: String,
    },
    /// Hash an explicit private address collection offline using APK-derived rules.
    GroupParticipantHashInspect {
        /// Private JSON array of address strings; local limit 64 KiB/1024 entries.
        #[arg(long)]
        input: PathBuf,
        /// Explicit hash version; this does not select an account feature.
        #[arg(long, value_parser = ["1", "2", "3"])]
        version: String,
        /// Prepare a set before hashing; otherwise preserve repeated entries.
        #[arg(long)]
        as_set: bool,
    },
    /// Resolve APK member-storage metadata offline from private JSON; prints explicit values.
    MexParticipantStorageInspect {
        /// Typed raw join/history, previous state and required clock_ms; local limit 16 KiB.
        #[arg(long)]
        input: PathBuf,
    },
    /// Inspect APK JID-map row selection offline without echoing private columns.
    JidMapRowInspect {
        /// Private typed row JSON; local limit 64 KiB/1024 rows. No account is opened.
        #[arg(long)]
        input: PathBuf,
    },
    /// Inspect MEX JSON presence offline; group-numbers explicitly reveals numeric metadata.
    MexResponseInspect {
        /// Private JSON payload file (local budget 1 MiB).
        #[arg(long)]
        input: PathBuf,
        /// Payload child supplied to the actual Rust node parser.
        #[arg(long, default_value = "result", value_parser = ["result", "update"])]
        child: String,
        /// Include the APK QueryGroupInfo callback gate; no group conversion or state update.
        #[arg(long)]
        group_info: bool,
        /// Explicitly print private group numeric metadata as decimal strings; requires --group-info.
        #[arg(long, requires = "group_info")]
        group_numbers: bool,
        /// Print recognized roles of object edges, before member/JID validation; requires --group-info.
        #[arg(long, requires = "group_info")]
        edge_roles: bool,
        /// Explicitly print private phash/history/join scalars; requires --group-info.
        #[arg(long, requires = "group_info")]
        participant_scalars: bool,
        /// Explicitly print private converted members; requires --group-info.
        #[arg(long, requires = "group_info")]
        participant_members: bool,
    },
    /// Find which classes and methods reference each anchor string constant.
    ///
    /// Output: for each anchor, the class descriptor, method name, proto shorty,
    /// and byte offset of the const-string instruction in the dex blob.
    /// Use this to select targets for `apk-smali` without a Java decompiler.
    ApkXref {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// String(s) to search for (exact match against const-string literals).
        #[arg(long = "anchor", required = true)]
        anchors: Vec<String>,
    },
    /// Find methods that invoke a target class/method pair.
    ApkCallers {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Exact target class descriptor (for example `LX/Foo;`).
        #[arg(long = "class")]
        class_name: String,
        /// Exact target method name.
        #[arg(long = "method")]
        method_name: String,
    },
    /// Find exact field read/write instructions across the APK DEX files.
    ApkFieldRefs {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Exact declaring class descriptor.
        #[arg(long = "class")]
        class_name: String,
        /// Exact field name.
        #[arg(long = "field")]
        field_name: String,
        /// Exact field type descriptor (for example I or Ljava/lang/String;).
        #[arg(long = "type")]
        field_type: String,
        /// Include writes only (iput/sput); otherwise include reads too.
        #[arg(long)]
        writes_only: bool,
    },
    /// Dump exact declared instance overrides, with optional interface ancestry.
    ApkVirtualOverrides {
        apk: PathBuf,
        /// Exact declaring class descriptor, for example LX/178;.
        #[arg(long = "class")]
        class_name: String,
        #[arg(long = "method")]
        method_name: String,
        /// Full DEX parameter/return descriptor, for example ()Z.
        #[arg(long)]
        signature: String,
        /// Also traverse declared interface edges; still not runtime method resolution.
        #[arg(long)]
        include_interfaces: bool,
    },
    /// Dump the Dalvik instruction stream for classes whose name contains `--class`.
    ///
    /// Resolves string, type, method, and field references symbolically.
    /// Combine with `apk-xref` output: run xref first to find the class name,
    /// then run smali to read its methods.
    ApkSmali {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Substring to match against class descriptors (e.g. `RegistrationManager`).
        #[arg(long = "class")]
        class_filter: String,
        /// Optional additional substring filter on method names.
        #[arg(long = "method")]
        method_filter: Option<String>,
        /// Include checked exception ranges and handler types (addresses in code units).
        #[arg(long)]
        exceptions: bool,
        /// Include full declared/invoked DEX parameter and return descriptors.
        #[arg(long)]
        signatures: bool,
    },
    /// Decode a protobuf-lite message descriptor's field numbers.
    ///
    /// Read `newMessageInfo`'s field-name array and encoded descriptor rather
    /// than assuming static field-number values were recovered. This pairs each
    /// name with its number. Reading a number any other way — from position in
    /// the name array, or from the public schema, or from memory — has produced
    /// wrong answers here before, and a wrong field number is self-consistent
    /// locally and unreadable by every real client.
    ApkProtoFields {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Substring to match against class descriptors (e.g. `LX/BZc`).
        #[arg(long = "class")]
        class_filter: String,
        /// Also print, labelled unverified, the method-order pairing for a
        /// class whose objects array cannot be followed exactly.
        #[arg(long)]
        literal_order: bool,
    },
    /// Protobuf-lite field numbers from a committed research disassembly
    /// (`docs/protocol/apk/**.txt`) that retained a `dynamicMethod`, for
    /// sessions without the APK. Follows the code that builds the objects
    /// array, including retained helpers from the same APK; refuses a class
    /// whose names and descriptor cannot be paired exactly.
    RetainedProtoFields {
        /// Retained disassembly file.
        path: PathBuf,
        /// Directory searched for retained helper bodies (default: the
        /// bundle directory's parent, e.g. `docs/protocol/apk`).
        #[arg(long)]
        helpers: Option<PathBuf>,
        /// Also print, labelled unverified, the method-order pairing for a
        /// class the exact path refuses.
        #[arg(long)]
        literal_order: bool,
    },
    /// Derive the comparison APK's `/v2/code` token for a phone number.
    ApkRegistrationToken {
        /// Path to the exact APK whose resources and signature are inputs.
        apk: PathBuf,
        /// Explicit E.164 country calling code (the token itself excludes it).
        #[arg(long)]
        country_code: u16,
        /// National significant number, digits only and without a trunk zero.
        #[arg(long)]
        national_number: String,
    },
    /// Assemble a token material archive from unpacked APK tree and logo source.
    ApkTokenMaterial {
        /// Directory containing unpacked APK: AndroidManifest.xml, classes.dex, META-INF, optional resources.arsc.
        #[arg(long)]
        from_dir: PathBuf,
        /// APK or ZIP to extract logo from.
        #[arg(long)]
        logo_from: PathBuf,
        /// Output ZIP file (mode 0600, refuses to overwrite).
        #[arg(long)]
        out: PathBuf,
        /// Optional request config JSON to verify derived token against.
        #[arg(long)]
        verify_config: Option<PathBuf>,
    },
    /// Extract reference facts (hashes, manifest fields, signing certificate) from an APK.
    ReferenceManifest {
        /// Path to the APK (kept outside the repository).
        apk: PathBuf,
        /// Compare against a committed manifest and fail on mismatch.
        #[arg(long)]
        check: Option<PathBuf>,
    },
}

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

#[cfg(feature = "photo-render")]
fn read_capture(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(32 * 1024 * 1024 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    Ok(data)
}

#[cfg(feature = "photo-render")]
fn photo_exif(path: &std::path::Path) -> Result<(), String> {
    use whatsapp_api::model::call_orientation::photo_pixels::exif::Camera1;
    let tags = Camera1::from_jpeg(&read_capture(path)?)?;
    println!(
        "{}",
        serde_json::to_string(&tags).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(feature = "photo-render")]
fn capture_jpeg(
    path: &std::path::Path,
    target: Option<&[u16]>,
    sample: bool,
    mirror: bool,
) -> Result<(), String> {
    use std::io::Write;
    use whatsapp_api::model::call_orientation::photo_pixels::capture::Capture;
    let data = read_capture(path)?;
    let capture = Capture {
        target: target
            .map(|t| t.try_into().map_err(|_| "expected two target dimensions"))
            .transpose()?,
        sample,
        mirror,
    };
    let jpeg = capture.jpeg(&data)?;
    std::io::stdout()
        .lock()
        .write_all(&jpeg)
        .map_err(|e| e.to_string())
}

#[cfg(feature = "photo-render")]
fn photo_jpeg(
    path: &std::path::Path,
    crop: Option<&[u16]>,
    photo: whatsapp_api::model::call_orientation::photo_pixels::Photo,
) -> Result<(), String> {
    use std::io::{Read, Write};
    let limit = photo.input_len()? as u64 + 1;
    let mut rgb = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit).read_to_end(&mut rgb))
        .map_err(|e| e.to_string())?;
    let jpeg = photo.jpeg_with_crop(
        rgb,
        crop.map(|dims| dims.try_into().map_err(|_| "expected two crop dimensions"))
            .transpose()?,
    )?;
    std::io::stdout()
        .lock()
        .write_all(&jpeg)
        .map_err(|e| e.to_string())
}

fn call_orientation(path: &std::path::Path) -> Result<(), String> {
    use std::io::Read;
    use whatsapp_api::model::call_orientation::{Orientation, Sample};
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(1048577)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1048576 {
        return Err("orientation samples exceed 1 MiB".into());
    }
    if bytes.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{') {
        if let Ok(trace) =
            serde_json::from_slice::<whatsapp_api::model::call_orientation::mode::Trace>(&bytes)
        {
            println!(
                "{}",
                serde_json::to_string(&trace.project()?).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        if let Ok(input) =
            serde_json::from_slice::<whatsapp_api::model::call_orientation::aspect::Input>(&bytes)
        {
            println!(
                "{}",
                serde_json::to_string(&input.project()).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        if let Ok(back) =
            serde_json::from_slice::<whatsapp_api::model::call_orientation::back::Back>(&bytes)
        {
            println!(
                "{}",
                serde_json::to_string(&back.project()).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        if let Ok(leave) =
            serde_json::from_slice::<whatsapp_api::model::call_orientation::pip::Leave>(&bytes)
        {
            println!(
                "{}",
                serde_json::to_string(&leave.project()).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        if let Ok(trace) =
            serde_json::from_slice::<whatsapp_api::model::call_orientation::pip::Trace>(&bytes)
        {
            println!(
                "{}",
                serde_json::to_string(&trace.project()?).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        let trace: whatsapp_api::model::call_orientation::fold::Trace =
            serde_json::from_slice(&bytes).map_err(|_| "invalid orientation trace")?;
        println!(
            "{}",
            serde_json::to_string(&trace.project()?).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let input: Vec<Sample> =
        serde_json::from_slice(&bytes).map_err(|_| "invalid orientation sample array")?;
    let mut state = Orientation::default();
    let steps = input
        .into_iter()
        .map(|sample| state.apply(sample))
        .collect::<Result<Vec<_>, _>>()?;
    println!(
        "{}",
        serde_json::to_string(&steps).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = workspace_root();
    let result = match cli.cmd {
        Cmd::ApkResearchBundle {
            apk,
            output,
            check,
            recipe,
        } => bundle::run(&apk, &output, check, recipe.as_deref()),
        Cmd::ApkTranslationIndex(args) => {
            let TranslationArgs {
                apk,
                id,
                audit_streams,
                decode_text,
                locale,
                arrays,
                display_values,
                display_records,
                selector_states,
                selector_theme,
                activity_themes,
                layout_themes,
                view_theme,
                density_dpi,
                sdk,
                screen_dp,
                styled_pool,
                night,
                channel_intro,
                call_wave,
                status_privacy,
                privacy_flags,
                privacy_lists,
                privacy_bindings,
                category,
                count,
                decimal,
                format_json,
            } = *args;
            translation_index::run(
                &apk,
                &id,
                audit_streams,
                decode_text,
                locale.as_deref(),
                night,
                translation_index::Choice {
                    arrays,
                    display_values,
                    display_records,
                    selector_states: selector_states.as_deref(),
                    selector_theme: selector_theme.as_deref(),
                    activity_themes,
                    layout_themes,
                    view_theme: view_theme.as_deref(),
                    screen_dp: screen_dp.map(|mut window| {
                        window.density_dpi = density_dpi;
                        window.sdk = sdk;
                        window
                    }),
                    styled_pool,
                    channel_intro,
                    call_wave: call_wave.as_deref(),
                    status_privacy: status_privacy.as_deref(),
                    privacy_flags: privacy_flags.as_deref(),
                    privacy_lists: &privacy_lists,
                    privacy_bindings: privacy_bindings.as_deref(),
                    form: category.as_deref(),
                    count,
                    decimal: decimal.as_deref(),
                    format_json: format_json.as_deref(),
                },
            )
        }
        #[cfg(feature = "photo-render")]
        Cmd::ApkPhotoExif { jpeg } => photo_exif(&jpeg),
        #[cfg(feature = "photo-render")]
        Cmd::ApkCaptureJpeg {
            jpeg,
            target,
            sample,
            mirror,
        } => capture_jpeg(&jpeg, target.as_deref(), sample, mirror),
        #[cfg(feature = "photo-render")]
        Cmd::ApkPhotoJpeg {
            rgb,
            width,
            height,
            degrees,
            mode,
            mirror,
            copy_status,
            crop,
        } => photo_jpeg(
            &rgb,
            crop.as_deref(),
            whatsapp_api::model::call_orientation::photo_pixels::Photo {
                size: [width, height],
                degrees,
                mode,
                requested: Some(mirror),
                copy_status,
            },
        ),
        Cmd::ApkCallOrientation { samples } => call_orientation(&samples),
        Cmd::ApkFileIndex { apk } => apk_files::export(&apk),
        Cmd::ApkFileDiff { old, new } => apk_files::compare(&old, &new),
        Cmd::ApkResearchDiff { old, new } => bundle::compare(&old, &new),
        Cmd::ApkCoverage { check } => coverage::run(&root, check),
        Cmd::ResearchVectors { set, check } => vectors::run(&root, set, check),
        Cmd::NativeSchema { library } => native::schema(&library),
        Cmd::NativeKemTrace {
            libraries,
            output,
            check,
        } => native::kem_trace(&libraries, &output, check),
        Cmd::NativeQemuCheck {
            rootfs,
            check,
            timeout_seconds,
        } => native::qemu_check(&rootfs, check, timeout_seconds),
        Cmd::JavaOracle {
            oracle,
            classpath,
            output,
        } => java_oracle::run(oracle, &classpath, &output),
        Cmd::ApkResearchRemap {
            apk,
            recipe,
            output,
        } => bundle::remap(&apk, &recipe, output.as_deref()),
        Cmd::ProtoGen => proto::generate(&root),
        Cmd::ProtoCheck => proto::check(&root),
        Cmd::DependencyAudit { strict } => deps::audit(&root, strict),
        Cmd::ReferenceManifest { apk, check } => manifest::run(&apk, check.as_deref()),
        Cmd::ApkStrings { apk, contains } => dex::run(&apk, &contains),
        Cmd::ApkTokens { apk, check } => dex::run_tokens(&apk, check.as_deref()),
        Cmd::ApkMexQueries {
            apk,
            operations,
            namespace,
            check,
        } => mex::extract(&apk, &namespace, &operations, check.as_deref()),
        Cmd::MexGroupPreview {
            queries,
            chat,
            id,
            context,
        } => mex::preview(&queries, &chat, &id, &context),
        Cmd::MexRoleInspect { value } => mex::inspect_role(value.as_deref()),
        Cmd::MexParticipantAddressInspect { value } => mex::inspect_participant_address(&value),
        Cmd::GroupParticipantHashInspect {
            input,
            version,
            as_set,
        } => mex::inspect_participant_hash(&input, &version, as_set),
        Cmd::MexParticipantStorageInspect { input } => mex::inspect_participant_storage(&input),
        Cmd::JidMapRowInspect { input } => jid_map::run(&input),
        Cmd::MexResponseInspect {
            input,
            child,
            group_info,
            group_numbers,
            edge_roles,
            participant_scalars,
            participant_members,
        } => mex::inspect_response(
            &input,
            &child,
            group_info,
            group_numbers,
            edge_roles,
            participant_scalars,
            participant_members,
        ),
        Cmd::ApkXref { apk, anchors } => xref::run_xref(&apk, &anchors),
        Cmd::ApkCallers {
            apk,
            class_name,
            method_name,
        } => xref::run_callers(&apk, &class_name, &method_name),
        Cmd::ApkFieldRefs {
            apk,
            class_name,
            field_name,
            field_type,
            writes_only,
        } => xref::run_field_refs(&apk, &class_name, &field_name, &field_type, writes_only),
        Cmd::ApkVirtualOverrides {
            apk,
            class_name,
            method_name,
            signature,
            include_interfaces,
        } => {
            if include_interfaces {
                xref::run_virtual_overrides_with_interfaces(
                    &apk,
                    &class_name,
                    &method_name,
                    &signature,
                    true,
                )
            } else {
                xref::run_virtual_overrides(&apk, &class_name, &method_name, &signature)
            }
        }
        Cmd::ApkSmali {
            apk,
            class_filter,
            method_filter,
            exceptions,
            signatures,
        } => xref::run_smali(
            &apk,
            &class_filter,
            method_filter.as_deref(),
            exceptions,
            signatures,
        ),
        Cmd::ApkProtoFields {
            apk,
            class_filter,
            literal_order,
        } => xref::run_proto_fields(&apk, &class_filter, literal_order),
        Cmd::RetainedProtoFields {
            path,
            helpers,
            literal_order,
        } => retained_descriptor::run_fields(&path, helpers.as_deref(), literal_order),
        Cmd::ApkRegistrationToken {
            apk,
            country_code,
            national_number,
        } => registration_token::run(&apk, country_code, &national_number),
        Cmd::ApkTokenMaterial {
            from_dir,
            logo_from,
            out,
            verify_config,
        } => token_material_archive::run(&from_dir, &logo_from, &out, verify_config.as_deref()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn participant_address_inspector_accepts_signed_private_values() {
        for value in ["-1-1@interop", "-0-1@interop", "--invalid-private-jid"] {
            let cli =
                Cli::try_parse_from(["xtask", "mex-participant-address-inspect", "--value", value])
                    .unwrap();
            assert!(
                matches!(cli.cmd, Cmd::MexParticipantAddressInspect { value: parsed } if parsed == value)
            );
        }
    }
}
