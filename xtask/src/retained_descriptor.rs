//! Protobuf-lite field numbers, paired exactly: from committed research
//! disassembly (`docs/protocol/apk/**.txt`, `retained-proto-fields`) or from
//! the APK (`apk-proto-fields`, which reads helper bodies from the same APK).
//!
//! Pairing a method's field-name literals with its encoded descriptor in
//! method order (what `apk-proto-fields` did before 2026-10-13) is wrong
//! whenever a shared helper writes a
//! name into the objects array: APK 2.26.37.71 `BZB.dynamicMethod` (document)
//! calls `LX/Ayp;->A1K`, which stores its argument at index 3 and the literal
//! `fileSha256_` at index 4 (retained in
//! `2.26.37.71-own-device-media/image-name-helper.txt`), so literal order loses
//! one name and shifts the rest. This reader instead executes the straight-line
//! path that builds the objects array: registers, `new-array`, `aput-object`,
//! and helper calls whose bodies are retained from the *same* APK (by SHA-256).
//! Anything it cannot follow exactly — an unretained helper receiving the array,
//! a branch, an unknown slot value — refuses the class rather than guessing.

use std::collections::BTreeMap;
use std::path::Path;

use crate::xref::{
    MethodDump, ProtoLayout, decode_proto_layout, is_presence_bookkeeping, pair_proto_fields,
    quoted_literal, unescape,
};

/// Helper-call nesting followed before refusing.
const MAX_HELPER_DEPTH: usize = 4;
/// Instructions executed per method before refusing (no loops are followed,
/// so this only bounds malformed input).
const MAX_STEPS: usize = 4096;
/// Largest objects array accepted; `Message` (`BZc`) needs 114 slots.
const MAX_ARRAY: i64 = 4096;

/// One retained `.method` section.
#[derive(Clone, Debug)]
pub(crate) struct Method {
    pub(crate) class: String,
    pub(crate) sha256: String,
    pub(crate) name: String,
    /// Parameter registers (static methods only; wide types take two).
    pub(crate) param_regs: Option<usize>,
    /// Full descriptor `(params)return`, when the render carries it. A helper
    /// is followed only on an exact match: shorties collide across overloads.
    pub(crate) descriptor: Option<String>,
    pub(crate) registers: usize,
    pub(crate) insns: Vec<Insn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Insn {
    pub(crate) offset: u32,
    /// Byte offset just past this instruction; the next one must start here.
    pub(crate) end: u32,
    pub(crate) mnemonic: String,
    pub(crate) operands: String,
}

/// Parse a retained disassembly file into its methods. Each method takes the
/// class and APK SHA-256 of the header above it. Comment lines are skipped
/// except a method's `# full signature`: they hold exception tables and notes,
/// never operands.
pub(crate) fn parse_retained(text: &str) -> Vec<Method> {
    let mut class = String::new();
    let mut sha256 = String::new();
    let mut methods: Vec<Method> = Vec::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("# APK-derived structural disassembly: ") {
            class = value.trim().to_owned();
            // A new header without its own SHA line must not inherit one.
            sha256.clear();
        } else if let Some(value) = line.strip_prefix("# APK SHA-256: ") {
            sha256 = value.trim().to_owned();
        } else if let Some(full) = line.trim_start().strip_prefix("# full signature: ") {
            if let Some(method) = methods.last_mut()
                && let Some((owner, rest)) = full.split_once("->")
                && owner == method.class
                && let Some(proto) = rest.strip_prefix(method.name.as_str())
            {
                method.descriptor = Some(proto.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix(".method ") {
            let name = rest.split('(').next().unwrap_or_default().to_owned();
            let shorty = rest
                .split_once('(')
                .and_then(|(_, tail)| tail.split_once(')'))
                .map(|(shorty, _)| shorty);
            let flags = attribute(rest, "flags=")
                .and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok());
            let is_static = flags.is_some_and(|f| f & 0x8 != 0);
            let param_regs = shorty.filter(|_| is_static).map(shorty_param_regs);
            let registers = attribute(rest, "registers=")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            methods.push(Method {
                class: class.clone(),
                sha256: sha256.clone(),
                name,
                param_regs,
                descriptor: None,
                registers,
                insns: Vec::new(),
            });
        } else if let Some(method) = methods.last_mut()
            && let Some(insn) = parse_insn(line)
        {
            method.insns.push(insn);
        }
    }
    methods
}

fn attribute<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let start = text.find(key)? + key.len();
    text[start..].split_whitespace().next()
}

/// `  002e..0032 op=13 const/16 v0, #0x72`
fn parse_insn(line: &str) -> Option<Insn> {
    let line = line.trim_start();
    let (range, rest) = line.split_once(' ')?;
    let (start, end) = range.split_once("..")?;
    let offset = u32::from_str_radix(start, 16).ok()?;
    let end = u32::from_str_radix(end, 16).ok()?;
    let rest = rest.strip_prefix("op=")?;
    let (_, rest) = rest.split_once(' ')?;
    let (mnemonic, operands) = rest.split_once(' ').unwrap_or((rest, ""));
    Some(Insn {
        offset,
        end,
        mnemonic: mnemonic.to_owned(),
        operands: operands.to_owned(),
    })
}

/// Retained static helper bodies, keyed by APK SHA-256, class and name.
#[derive(Default)]
pub(crate) struct Helpers {
    by_key: BTreeMap<(String, String, String), Vec<Method>>,
}

impl Helpers {
    pub(crate) fn add(&mut self, methods: Vec<Method>) {
        for method in methods {
            // Without its build's SHA-256 a body could be matched to any build.
            if method.param_regs.is_some() && !method.sha256.is_empty() {
                let key = (
                    method.sha256.clone(),
                    method.class.clone(),
                    method.name.clone(),
                );
                self.by_key.entry(key).or_default().push(method);
            }
        }
    }

    /// Every retained `.txt` under `root`.
    pub(crate) fn load(root: &Path) -> Result<Self, String> {
        let mut helpers = Self::default();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let entries = std::fs::read_dir(&dir)
                .map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                // Symlinks are not followed: the helper set is the tree itself.
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_dir() {
                    stack.push(path);
                } else if kind.is_file() && path.extension().is_some_and(|e| e == "txt") {
                    match std::fs::read_to_string(&path) {
                        Ok(text) => helpers.add(parse_retained(&text)),
                        Err(e) => eprintln!("skipping {}: {e}", path.display()),
                    }
                }
            }
        }
        Ok(helpers)
    }

    /// The one body for this call's exact descriptor. Several retained copies
    /// must agree, or the call is treated as unknown.
    fn find(&self, sha256: &str, class: &str, name: &str, descriptor: &str) -> Option<&Method> {
        if sha256.is_empty() {
            return None;
        }
        let bodies = self
            .by_key
            .get(&(sha256.to_owned(), class.to_owned(), name.to_owned()))?;
        let matching: Vec<_> = bodies
            .iter()
            .filter(|m| m.descriptor.as_deref() == Some(descriptor))
            .collect();
        let first = *matching.first()?;
        matching
            .iter()
            .all(|m| m.insns == first.insns && m.registers == first.registers)
            .then_some(first)
    }
}

/// Where helper bodies come from: retained files, or the APK itself.
pub(crate) trait HelperSource {
    /// The one static body for `class->name` with exactly this descriptor.
    fn body(&mut self, build: &str, class: &str, name: &str, descriptor: &str) -> Option<Method>;
    /// How a refusal describes a call whose body is unavailable.
    fn missing(&self) -> &'static str;
}

impl HelperSource for Helpers {
    fn body(&mut self, build: &str, class: &str, name: &str, descriptor: &str) -> Option<Method> {
        self.find(build, class, name, descriptor).cloned()
    }

    fn missing(&self) -> &'static str {
        "whose body is not retained"
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Int(i64),
    Str(String),
    Arr(usize),
    Class(String),
    /// A static non-String field.
    Object,
    /// The result of a call that was not followed: `"{call}, {why}"`.
    Opaque(String),
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
enum Slot {
    Class(String),
    Name(String),
    Object,
}

#[derive(Clone)]
struct Arrays {
    slots: Vec<Vec<Option<Val>>>,
    /// Why an array may hold anything: it was handed to code that was not
    /// followed, or written in a way that was not modelled.
    poisoned: Vec<Option<String>>,
}

impl Arrays {
    fn poison(&mut self, id: usize, why: &str) {
        self.poisoned[id].get_or_insert_with(|| why.to_owned());
    }

    fn poison_all(&mut self, why: &str) {
        for id in 0..self.poisoned.len() {
            self.poison(id, why);
        }
    }
}

/// What following one method produced.
enum Outcome {
    Returned(Val),
    Descriptor {
        info: Val,
        objects: Val,
    },
    /// `throw`, or a `return` on the entry path before `newMessageInfo`.
    Ended,
}

struct Ctx<'a> {
    helpers: &'a mut dyn HelperSource,
    used: Vec<String>,
}

/// `(field number, name)` pairs and the helpers that supplied names.
type Decoded = (Vec<(u32, String)>, Vec<String>);

/// The decoded `(field number, name)` pairs of a retained `dynamicMethod`, and
/// the helpers it went through.
pub(crate) fn descriptor_fields(
    method: &Method,
    helpers: &mut dyn HelperSource,
) -> Result<Decoded, String> {
    let mut ctx = Ctx {
        helpers,
        used: Vec::new(),
    };
    let regs = vec![Val::Unknown; method.registers.max(1)];
    let mut arrays = Arrays {
        slots: Vec::new(),
        poisoned: Vec::new(),
    };
    let (info, objects) = entry_descriptor(&mut ctx, method, regs, &mut arrays)?;
    let Val::Str(info) = info else {
        return Err("descriptor argument is not a string constant".into());
    };
    let id = match objects {
        Val::Arr(id) => id,
        Val::Opaque(call) => return Err(format!("objects array comes from {call}")),
        _ => return Err("objects argument is not a followed array".into()),
    };
    if let Some(why) = &arrays.poisoned[id] {
        return Err(format!("objects array {why}"));
    }
    let mut slots = Vec::new();
    for (index, value) in arrays.slots[id].iter().enumerate() {
        slots.push(match value {
            Some(Val::Str(s)) => Slot::Name(s.clone()),
            Some(Val::Class(c)) => Slot::Class(c.clone()),
            Some(Val::Object) => Slot::Object,
            Some(Val::Opaque(call)) => {
                return Err(format!("objects[{index}] comes from {call}"));
            }
            Some(_) => return Err(format!("objects[{index}] holds an unknown value")),
            None => return Err(format!("objects[{index}] is never written")),
        });
    }
    let info = unescape(&info);
    let layout = decode_proto_layout(&info).map_err(str::to_owned)?;
    if layout.groups != 0 {
        return Ok((oneof_fields(&layout, &slots)?, ctx.used));
    }
    let numbers: Vec<_> = layout.fields.iter().map(|f| f.number).collect();
    let words = layout.words;
    let leading = slots
        .iter()
        .take(words)
        .filter(|slot| matches!(slot, Slot::Name(n) if is_presence_bookkeeping(n)))
        .count();
    if leading != words || slots.len() < words {
        return Err(format!(
            "descriptor has {words} presence words but objects does not start with {words} bitField names"
        ));
    }
    let mut names = Vec::new();
    for slot in slots.into_iter().skip(words) {
        let Slot::Name(name) = slot else { continue };
        let field = name
            .strip_suffix('_')
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let Some(field) = field else {
            return Err(format!(
                "objects holds a string that is not a field name: {name:?}"
            ));
        };
        if is_presence_bookkeeping(&name) {
            return Err(format!("{name} after the presence words"));
        }
        names.push(field.to_owned());
    }
    if numbers.len() != names.len() {
        return Err(format!(
            "decoded {} fields against {} names",
            numbers.len(),
            names.len()
        ));
    }
    Ok((numbers.into_iter().zip(names).collect(), ctx.used))
}

// Android 2.26.43.72 MessageSchema.newSchemaForRawMessageInfo
// 037e..0400. A case has no individual string in the objects array.
// Emit a structural label instead of guessing the original source name.
fn oneof_fields(layout: &ProtoLayout, slots: &[Slot]) -> Result<Vec<(u32, String)>, String> {
    let mut cursor = slots.iter();
    let name = |slot: Option<&Slot>| -> Result<String, String> {
        let Some(Slot::Name(raw)) = slot else {
            return Err("expected field name".into());
        };
        raw.strip_suffix('_')
            .filter(|s| {
                !s.is_empty()
                    && !is_presence_bookkeeping(raw)
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .map(str::to_owned)
            .ok_or_else(|| "invalid field name".into())
    };
    let mut groups = Vec::new();
    for _ in 0..layout.groups {
        let value = name(cursor.next())?;
        let case = name(cursor.next())?;
        if case != format!("{value}Case") || groups.contains(&value) {
            return Err("inconsistent oneof storage pair".into());
        }
        groups.push(value);
    }
    for i in 0..layout.words {
        if !matches!(cursor.next(),Some(Slot::Name(n)) if *n==format!("bitField{i}_")) {
            return Err("missing oneof presence word".into());
        }
    }
    let mut pairs = Vec::new();
    for field in &layout.fields {
        let base = field.kind & 0xff;
        let mut label = match field.group {
            Some(index) => format!("{}[{}]", groups[index], field.number),
            None => name(cursor.next())?,
        };
        if matches!(base, 27 | 49 | 60 | 68) {
            let Some(Slot::Class(class)) = cursor.next() else {
                return Err("missing message class".into());
            };
            if !class.starts_with('L')
                || !class.ends_with(';')
                || class.len() < 3
                || class.chars().any(char::is_whitespace)
            {
                return Err("invalid message class".into());
            }
            if field.group.is_some() {
                label.push_str(&format!(" {class}"))
            }
        }
        // Enum verifiers and map defaults each occupy a non-name slot.
        let verifier = matches!(base, 12 | 30 | 44 | 63)
            && (layout.proto2 || field.kind & 0x800 != 0)
            || base == 50 && field.kind & 0x800 != 0;
        for _ in 0..usize::from(base == 50) + usize::from(verifier) {
            if !matches!(cursor.next(), Some(Slot::Object)) {
                return Err("missing verifier or map default".into());
            }
        }
        pairs.push((field.number, label));
    }
    if cursor.next().is_some() {
        return Err("unused oneof object slots".into());
    }
    Ok(pairs)
}

/// Follow the entry method. A leading `packed-switch` on the
/// `MethodToInvoke` ordinal fans out; exactly one case must reach
/// `newMessageInfo`, so no enum ordinal is assumed.
fn entry_descriptor(
    ctx: &mut Ctx<'_>,
    method: &Method,
    regs: Vec<Val>,
    arrays: &mut Arrays,
) -> Result<(Val, Val), String> {
    let mut targets = Vec::new();
    if let Outcome::Descriptor { info, objects } = follow(
        ctx,
        method,
        first_offset(method)?,
        regs,
        arrays,
        0,
        Some(&mut targets),
    )? {
        return Ok((info, objects));
    }
    let Some((switch_regs, cases)) = targets.pop() else {
        return Err("no newMessageInfo call on the followed path".into());
    };
    // Other cases (the parser's double-checked lock, for one) branch and are
    // not followed. That is safe only while the call site is unique: a case
    // that fails then cannot reach a second, differently built descriptor.
    let calls: Vec<u32> = method
        .insns
        .iter()
        .filter(|i| i.mnemonic.starts_with("invoke-") && is_new_message_info(&i.operands))
        .map(|i| i.offset)
        .collect();
    let [call] = calls[..] else {
        return Err(format!("{} newMessageInfo call sites", calls.len()));
    };
    // The case whose block holds the call, for a precise refusal reason.
    let home = cases.iter().copied().filter(|t| *t <= call).max();
    let mut found = Vec::new();
    let mut home_error = None;
    for target in cases {
        let mut branch = arrays.clone();
        let before = ctx.used.len();
        let outcome = follow(
            ctx,
            method,
            target,
            switch_regs.clone(),
            &mut branch,
            0,
            None,
        );
        let used = ctx.used.split_off(before);
        match outcome {
            Ok(Outcome::Descriptor { info, objects }) => found.push((info, objects, branch, used)),
            Err(error) if Some(target) == home => home_error = Some(error),
            _ => {}
        }
    }
    match found.pop() {
        Some((info, objects, branch, used)) if found.is_empty() => {
            *arrays = branch;
            ctx.used.extend(used);
            Ok((info, objects))
        }
        Some(_) => Err("more than one switch case reaches newMessageInfo".into()),
        None => Err(home_error.unwrap_or_else(|| "no switch case reaches newMessageInfo".into())),
    }
}

type SwitchTargets = Vec<(Vec<Val>, Vec<u32>)>;

/// Follow straight-line code from `start`. `switch` is `Some` only on the
/// entry method's first pass: a `packed-switch` there records the register
/// state and case targets and stops.
fn follow(
    ctx: &mut Ctx<'_>,
    method: &Method,
    start: u32,
    mut regs: Vec<Val>,
    arrays: &mut Arrays,
    depth: usize,
    mut switch: Option<&mut SwitchTargets>,
) -> Result<Outcome, String> {
    let first = method
        .insns
        .iter()
        .position(|i| i.offset == start)
        .ok_or_else(|| format!("no instruction at {start:#x}"))?;
    let mut result = Val::Unknown;
    for index in (first..).take(MAX_STEPS) {
        let Some(insn) = method.insns.get(index) else {
            return Err("ran past the end of the retained method".into());
        };
        if index > first && method.insns[index - 1].end != insn.offset {
            return Err(format!(
                "retained code is not contiguous at {:#x}",
                insn.offset
            ));
        }
        let ops = &insn.operands;
        let m = insn.mnemonic.as_str();
        let named = operand_regs(ops);
        let count = regs.len();
        let reg = |n: usize| -> Result<usize, String> {
            named
                .get(n)
                .copied()
                .filter(|r| *r < count)
                .ok_or_else(|| format!("bad register operand in {m} {ops}"))
        };
        match m {
            "nop" => {}
            "const/4" | "const/16" | "const" | "const/high16" => {
                let dst = reg(0)?;
                regs[dst] = literal_int(ops).map_or(Val::Unknown, Val::Int);
            }
            "const-string" | "const-string/jumbo" => {
                let dst = reg(0)?;
                regs[dst] = quoted_literal(ops).map_or(Val::Unknown, Val::Str);
            }
            "const-class" => {
                regs[reg(0)?] = match ops.split_once(',') {
                    Some((_, c)) => Val::Class(c.trim().to_owned()),
                    None => Val::Unknown,
                }
            }
            "sget-object" => {
                let dst = reg(0)?;
                regs[dst] = if ops.ends_with(":Ljava/lang/String;") {
                    Val::Unknown
                } else {
                    Val::Object
                };
            }
            "move-object" | "move-object/from16" | "move-object/16" => {
                let (dst, src) = (reg(0)?, reg(1)?);
                regs[dst] = regs[src].clone();
            }
            "move-result-object" | "move-result" => {
                let dst = reg(0)?;
                regs[dst] = std::mem::replace(&mut result, Val::Unknown);
            }
            "new-array" => {
                let (dst, size) = (reg(0)?, reg(1)?);
                regs[dst] = match regs[size] {
                    Val::Int(n) if (0..=MAX_ARRAY).contains(&n) => {
                        arrays.slots.push(vec![None; n as usize]);
                        arrays.poisoned.push(None);
                        Val::Arr(arrays.slots.len() - 1)
                    }
                    _ => Val::Unknown,
                };
            }
            "aput-object" => {
                let (value, array, idx) = (reg(0)?, reg(1)?, reg(2)?);
                match (&regs[array], &regs[idx]) {
                    (Val::Arr(id), Val::Int(i))
                        if (0..arrays.slots[*id].len() as i64).contains(i) =>
                    {
                        let (id, i) = (*id, *i as usize);
                        if arrays.slots[id][i].is_some() {
                            arrays.poison(id, &format!("has slot {i} written twice"));
                        }
                        if let Val::Arr(inner) = regs[value] {
                            arrays.poison(inner, "escapes into another array");
                        }
                        arrays.slots[id][i] = Some(regs[value].clone());
                    }
                    (Val::Arr(id), _) => {
                        let id = *id;
                        arrays.poison(id, "is written at an unknown index");
                        // The stored array is now reachable through `id` too.
                        if let Val::Arr(inner) = regs[value] {
                            arrays.poison(inner, "escapes into another array");
                        }
                    }
                    _ => arrays.poison_all("may be written through an unknown reference"),
                }
            }
            "packed-switch" => {
                let Some(targets) = switch.take() else {
                    return Err("switch inside the followed path".into());
                };
                targets.push((regs.clone(), case_targets(ops)?));
                return Ok(Outcome::Ended);
            }
            "return-object" => return Ok(Outcome::Returned(regs[reg(0)?].clone())),
            "return-void" | "return" | "return-wide" => return Ok(Outcome::Returned(Val::Unknown)),
            "throw" => return Ok(Outcome::Ended),
            _ if m.starts_with("invoke-") => {
                let args: Vec<Val> = operand_regs(invoke_braces(ops))
                    .into_iter()
                    .map(|r| regs.get(r).cloned().ok_or("bad invoke register"))
                    .collect::<Result<_, _>>()?;
                let (class, name) = invoke_target(ops).ok_or("unparsed invoke target")?;
                let descriptor = invoke_descriptor(ops);
                if is_new_message_info(ops) {
                    let [_, info, objects] = <[Val; 3]>::try_from(args)
                        .map_err(|_| "newMessageInfo with an unexpected argument count")?;
                    return Ok(Outcome::Descriptor { info, objects });
                }
                let static_call = m == "invoke-static" && depth < MAX_HELPER_DEPTH;
                // Only an exact descriptor names one overload, and its
                // parameter registers must be the call's argument registers.
                let full = descriptor.filter(|d| descriptor_param_regs(d) == Some(args.len()));
                let helper = full
                    .filter(|_| static_call)
                    .and_then(|d| ctx.helpers.body(&method.sha256, class, name, d));
                match helper {
                    Some(helper) => {
                        // Static arguments occupy the callee's last registers.
                        let mut callee = vec![Val::Unknown; helper.registers.max(args.len())];
                        let base = callee.len() - args.len();
                        callee[base..].clone_from_slice(&args);
                        let used = format!("{class}->{name}");
                        if !ctx.used.contains(&used) {
                            ctx.used.push(used);
                        }
                        let start = first_offset(&helper)?;
                        match follow(ctx, &helper, start, callee, arrays, depth + 1, None)? {
                            Outcome::Returned(value) => result = value,
                            _ => return Err(format!("helper {class}->{name} did not return")),
                        }
                    }
                    None => {
                        // Code that is not followed may write any array it receives.
                        let call = if !static_call {
                            format!("{class}->{name}, which is not followed ({m})")
                        } else if full.is_none() {
                            format!(
                                "{class}->{name}, whose call is rendered without its full signature"
                            )
                        } else {
                            format!("{class}->{name}, {}", ctx.helpers.missing())
                        };
                        for arg in &args {
                            if let Val::Arr(id) = arg {
                                arrays.poison(*id, &format!("was passed to {call}"));
                            }
                        }
                        result = Val::Opaque(call);
                    }
                }
            }
            _ if m.starts_with("if-")
                || m.starts_with("goto")
                || m.starts_with("sparse-switch")
                || m.starts_with("fill-array")
                || m.starts_with("filled-new-array") =>
            {
                return Err(format!("{m} on the followed path is not modelled"));
            }
            _ if m.starts_with("aput") => {
                if let Val::Arr(id) = regs[reg(1)?] {
                    arrays.poison(id, &format!("is written by {m}"));
                }
            }
            _ if m.starts_with("iput") || m.starts_with("sput") => {
                // An array stored in a field can be written by code not followed.
                if let Val::Arr(id) = regs[reg(0)?] {
                    arrays.poison(id, &format!("escapes through {m}"));
                }
            }
            _ if m.starts_with("monitor-") || m == "check-cast" => {}
            // Every other instruction writes its first register. Older renders
            // print some writes (moves, `move-result-wide`, arithmetic) and
            // unknown opcodes (`??`) without operands; a skipped write would
            // leave a stale value, so those are refused, never ignored.
            _ => {
                let dst = reg(0).map_err(|_| {
                    format!(
                        "{m} at {:#x} is rendered without its destination register",
                        insn.offset
                    )
                })?;
                regs[dst] = Val::Unknown;
            }
        }
    }
    Err("instruction budget exhausted".into())
}

fn is_new_message_info(ops: &str) -> bool {
    invoke_target(ops)
        == Some((
            "Lcom/google/protobuf/GeneratedMessageLite;",
            "newMessageInfo",
        ))
}

/// A whole retained body starts at offset 0; an excerpt is not followed.
fn first_offset(method: &Method) -> Result<u32, String> {
    match method.insns.first() {
        Some(insn) if insn.offset == 0 => Ok(0),
        Some(_) => Err(format!(
            "{}->{} is retained only in part",
            method.class, method.name
        )),
        None => Err(format!(
            "{}->{} has no retained body",
            method.class, method.name
        )),
    }
}

/// Registers named in an operand list, in order: `v0, v2, v1`, `{v2}`, or a
/// range `{v2..v11}`.
fn operand_regs(ops: &str) -> Vec<usize> {
    let head = ops.split(['"', '#']).next().unwrap_or_default();
    let head = head.split(", L").next().unwrap_or(head);
    let mut out = Vec::new();
    for token in head.split([',', ' ', '{', '}']) {
        if let Some((a, b)) = token.split_once("..") {
            if let (Some(a), Some(b)) = (register(a), register(b))
                && a <= b
                && b - a < 256
            {
                out.extend(a..=b);
            }
        } else if let Some(r) = register(token) {
            out.push(r);
        }
    }
    out
}

fn register(token: &str) -> Option<usize> {
    token.strip_prefix('v')?.parse().ok()
}

fn invoke_braces(ops: &str) -> &str {
    ops.split_once('}').map_or("", |(braces, _)| braces)
}

/// `{v2, v0}, LX/Ayo;->A1P(VLL)` → (`LX/Ayo;`, `A1P`).
fn invoke_target(ops: &str) -> Option<(&str, &str)> {
    let (_, target) = ops.split_once("}, ")?;
    let (class, rest) = target.split_once("->")?;
    let name = rest.split('(').next()?;
    Some((class, name))
}

/// The call's full descriptor, `([Ljava/lang/Object;Ljava/lang/Object;)V`;
/// `None` for a shorty-only render such as `(VLL)`.
fn invoke_descriptor(ops: &str) -> Option<&str> {
    let (_, target) = ops.split_once("}, ")?;
    let (_, rest) = target.split_once("->")?;
    let proto = &rest[rest.find('(')?..];
    let (_, ret) = proto.split_once(')')?;
    (!ret.is_empty()).then_some(proto)
}

/// Parameter registers a JVM descriptor takes (`J`/`D` take two).
fn descriptor_param_regs(descriptor: &str) -> Option<usize> {
    let params = descriptor.strip_prefix('(')?.split_once(')')?.0;
    let mut chars = params.chars();
    let mut regs = 0;
    while let Some(c) = chars.next() {
        let mut c = c;
        let mut array = false;
        while c == '[' {
            array = true;
            c = chars.next()?;
        }
        if c == 'L' {
            chars.by_ref().find(|c| *c == ';')?;
        } else if !"ZBSCIJFD".contains(c) {
            return None;
        }
        regs += if !array && matches!(c, 'J' | 'D') {
            2
        } else {
            1
        };
    }
    Some(regs)
}

/// `v0, #0x72`; a signed annotation such as `#0xff (-1)` uses its decimal.
fn literal_int(ops: &str) -> Option<i64> {
    let (_, lit) = ops.split_once('#')?;
    if let Some((_, signed)) = lit.split_once('(') {
        return signed.trim_end_matches(')').parse().ok();
    }
    i64::from_str_radix(lit.trim().strip_prefix("0x")?, 16).ok()
}

/// `cases=[0:@0x1c, 1:@0x26, ...]` as byte offsets.
fn case_targets(ops: &str) -> Result<Vec<u32>, String> {
    let list = ops
        .split_once("cases=[")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .ok_or("unparsed packed-switch")?;
    list.split(", ")
        .filter(|case| !case.is_empty())
        .map(|case| {
            case.split_once(":@0x")
                .and_then(|(_, hex)| u32::from_str_radix(hex, 16).ok())
                .ok_or_else(|| format!("unparsed case {case}"))
        })
        .collect()
}

/// `xtask retained-proto-fields`: print every `dynamicMethod` in `path` whose
/// objects array and descriptor pair exactly; helpers are looked up under
/// `helpers` (default: the bundle directory's parent, `docs/protocol/apk`).
/// With `literal_order`, a class the exact path refuses is paired the way
/// `apk-proto-fields` used to pair it (field-name literals in method order),
/// under a header that says so: that pairing is wrong whenever an unfollowed
/// helper also writes a name, which a matching count does not rule out.
pub fn run_fields(path: &Path, helpers: Option<&Path>, literal_order: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    // The default is the bundle tree (`docs/protocol/apk/<bundle>/<file>`);
    // anywhere else it could be an arbitrary directory, so ask for it.
    let root = match helpers {
        Some(root) => root.to_path_buf(),
        None => path
            .parent()
            .and_then(Path::parent)
            .filter(|root| root.file_name().is_some_and(|name| name == "apk"))
            .ok_or_else(|| {
                format!(
                    "{} is not in a docs/protocol/apk/<bundle>/ directory; pass --helpers",
                    path.display()
                )
            })?
            .to_path_buf(),
    };
    let mut helpers = Helpers::load(&root)?;
    let printed = parse_retained(&text)
        .iter()
        .filter(|method| method.name == "dynamicMethod")
        .filter(|method| report(method, &mut helpers, literal_order))
        .count();
    if printed == 0 {
        return Err(format!(
            "no protobuf descriptor decoded in {}",
            path.display()
        ));
    }
    Ok(())
}

/// Decode one `dynamicMethod` and print it, or say why not; `true` if printed.
pub(crate) fn report(method: &Method, helpers: &mut dyn HelperSource, literal_order: bool) -> bool {
    let reason = match descriptor_fields(method, helpers) {
        Ok((pairs, used)) => {
            println!("# {}  ({} fields)", method.class, pairs.len());
            for helper in used {
                println!("#   followed helper {helper}");
            }
            print_pairs(&pairs);
            return true;
        }
        Err(reason) => reason,
    };
    let literals: Vec<String> = method
        .insns
        .iter()
        .filter_map(|insn| quoted_literal(&insn.operands))
        .collect();
    match (pair_proto_fields(&literals), literal_order) {
        (Ok(pairs), true) => {
            println!(
                "# {}  ({} fields, LITERAL ORDER, unverified: {reason})",
                method.class,
                pairs.len()
            );
            print_pairs(&pairs);
            true
        }
        (Ok(pairs), false) => {
            eprintln!(
                "{}: {reason}; not guessing (--literal-order pairs {} names in method order, unverified)",
                method.class,
                pairs.len()
            );
            false
        }
        (Err(literal), _) => {
            eprintln!(
                "{}: {reason}; literal order: {literal}; not guessing",
                method.class
            );
            false
        }
    }
}

fn print_pairs(pairs: &[(u32, String)]) {
    for (number, name) in pairs {
        println!("{number:>4}  {name}");
    }
}

/// A method read from the APK, in the retained form the simulator follows.
/// Register-flow operands are used, so moves and results carry registers.
pub(crate) fn from_dump(dump: &MethodDump, build: &str) -> Method {
    let is_static = dump.access_flags & 0x8 != 0;
    Method {
        class: dump.class_name.clone(),
        sha256: build.to_owned(),
        name: dump.method_name.clone(),
        param_regs: is_static.then(|| shorty_param_regs(&dump.method_proto)),
        descriptor: dump.method_signature.as_ref().ok().cloned(),
        registers: usize::from(dump.registers),
        insns: dump
            .insns
            .iter()
            .map(|insn| Insn {
                offset: insn.byte_off as u32,
                end: (insn.byte_off + insn.width * 2) as u32,
                mnemonic: insn.mnemonic.to_owned(),
                // Invokes carry the checked full descriptor when it resolved,
                // so helper lookup can tell overloads with one shorty apart.
                operands: match &insn.signature_annotation {
                    Some(Ok(full)) => full.clone(),
                    _ => crate::bundle::instruction_annotation(insn, true).to_owned(),
                },
            })
            .collect(),
    }
}

fn shorty_param_regs(shorty: &str) -> usize {
    shorty
        .chars()
        .skip(1)
        .map(|c| if matches!(c, 'J' | 'D') { 2 } else { 1 })
        .sum()
}

/// Helper bodies read from the APK on demand (one DEX scan per helper).
pub(crate) struct ApkHelpers {
    apk: std::path::PathBuf,
    cache: BTreeMap<(String, String), Vec<Method>>,
}

impl ApkHelpers {
    pub(crate) fn new(apk: &Path) -> Self {
        Self {
            apk: apk.to_path_buf(),
            cache: BTreeMap::new(),
        }
    }
}

impl HelperSource for ApkHelpers {
    fn body(&mut self, build: &str, class: &str, name: &str, descriptor: &str) -> Option<Method> {
        let key = (class.to_owned(), name.to_owned());
        if !self.cache.contains_key(&key) {
            // A failed scan leaves the call unfollowed (and the class refused);
            // say why, so it is not mistaken for an absent method.
            let found = match crate::xref::apk_smali(&self.apk, class, Some(name)) {
                Ok(methods) => methods
                    .iter()
                    .filter(|m| m.class_name == class && m.method_name == name)
                    .map(|m| from_dump(m, build))
                    .collect(),
                Err(e) => {
                    eprintln!("{class}->{name}: APK scan failed: {e}");
                    Vec::new()
                }
            };
            self.cache.insert(key.clone(), found);
        }
        let matching: Vec<_> = self.cache[&key]
            .iter()
            .filter(|m| m.param_regs.is_some() && m.descriptor.as_deref() == Some(descriptor))
            .collect();
        match matching[..] {
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    fn missing(&self) -> &'static str {
        "whose static body was not found in the APK"
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str =
        include_str!("../../docs/protocol/apk/2.26.37.71-own-device-media/document-descriptor.txt");
    const BIT_FIELD: &str = include_str!(
        "../../docs/protocol/apk/2.26.37.71-adv-details-serialization/descriptor-bit-field.txt"
    );
    const FILE_SHA_HELPER: &str =
        include_str!("../../docs/protocol/apk/2.26.37.71-own-device-media/image-name-helper.txt");
    const CONVERSATION: &str =
        include_str!("../../docs/protocol/apk/2.26.37.71-token-import/conversation-descriptor.txt");
    const PRESENCE_ARRAY: &str =
        include_str!("../../docs/protocol/apk/2.26.37.71-token-import/presence-array-helper.txt");
    const ID_ARRAY: &str =
        include_str!("../../docs/protocol/apk/2.26.37.71-token-import/id-array-helper.txt");

    fn helpers(files: &[&str]) -> Helpers {
        let mut helpers = Helpers::default();
        for text in files {
            helpers.add(parse_retained(text));
        }
        helpers
    }

    fn entry(text: &str) -> Method {
        parse_retained(text)
            .into_iter()
            .find(|m| m.name == "dynamicMethod")
            .expect("retained dynamicMethod")
    }

    fn number(pairs: &[(u32, String)], name: &str) -> u32 {
        pairs
            .iter()
            .find(|(_, n)| n == name)
            .map(|(n, _)| *n)
            .unwrap()
    }

    #[test]
    fn oneof_status_classes_and_exact_slots() {
        const STATUS: &str =
            include_str!("../../docs/protocol/apk/2.26.43.72-oneof/oneof-status.txt");
        const HELPER: &str =
            include_str!("../../docs/protocol/apk/2.26.43.72-oneof/oneof-helper.txt");
        let read = |text: &str| descriptor_fields(&entry(text), &mut helpers(&[HELPER]));
        let (pairs, used) = read(STATUS).unwrap();
        assert_eq!(used, ["LX/DBb;->A1A"]);
        assert_eq!(pairs.len(), 8);
        assert_eq!(number(&pairs, "type"), 1);
        assert_eq!(number(&pairs, "actionUrl"), 2);
        for (i, class) in ["LDN", "LDW", "LDf", "LDI", "LDJ", "LDH"]
            .iter()
            .enumerate()
        {
            let n = i as u32 + 3;
            assert_eq!(
                number(&pairs, &format!("attributionData[{n}] LX/{class};")),
                n
            );
        }
        for broken in [
            STATUS.replace("attributionDataCase_", "otherCase_"),
            STATUS.replace("const-class v1, LX/LDN;", "const-string v1, \"fake_\""),
            STATUS.replace(r"\u{8}<\0", r"\u{8}<\u{1}"),
        ] {
            assert_ne!(broken, STATUS);
            assert!(read(&broken).is_err());
        }
        assert!(descriptor_fields(&entry(STATUS), &mut helpers(&[])).is_err());
    }

    #[test]
    fn oneof_scalar_groups_are_indexed_and_bounded() {
        let info = "\0\u{2}\u{2}\0\u{1}\u{2}\u{2}\0\0\0\u{1}\u{3b}\u{1}\u{2}\u{3a}\0";
        let layout = decode_proto_layout(info).unwrap();
        let mut slots = ["a_", "aCase_", "b_", "bCase_"]
            .map(|s| Slot::Name(s.to_owned()))
            .to_vec();
        assert_eq!(
            oneof_fields(&layout, &slots).unwrap(),
            [(1, "b[1]".into()), (2, "a[2]".into())]
        );
        slots.push(Slot::Object);
        assert!(oneof_fields(&layout, &slots).is_err());
        for end in 0..info.len() {
            assert!(decode_proto_layout(&info[..end]).is_err())
        }
        assert!(crate::xref::decode_proto_field_numbers(info).is_err());
    }

    #[test]
    fn document_names_written_by_a_retained_helper_are_placed_exactly() {
        let (pairs, used) = descriptor_fields(
            &entry(DOCUMENT),
            &mut helpers(&[BIT_FIELD, FILE_SHA_HELPER]),
        )
        .unwrap();
        assert_eq!(pairs.len(), 21);
        assert_eq!(used, ["LX/6al;->A1W", "LX/Ayp;->A1K"]);
        // Independent of this reader: the document tags the sender already
        // uses (transport/media.rs `Document`, traced against the APK), and
        // fileSha256, which only the helper writes (Ayp.A1K stores it at
        // objects[4]). Literal order loses it and shifts every later name.
        for (name, tag) in [
            ("url", 1),
            ("mimetype", 2),
            ("title", 3),
            ("fileSha256", 4),
            ("fileLength", 5),
            ("mediaKey", 7),
            ("fileName", 8),
            ("fileEncSha256", 9),
            ("caption", 20),
        ] {
            assert_eq!(number(&pairs, name), tag, "{name}");
        }
        let literals: Vec<String> = entry(DOCUMENT)
            .insns
            .iter()
            .filter_map(|i| quoted_literal(&i.operands))
            .collect();
        assert_eq!(
            pair_proto_fields(&literals).unwrap_err(),
            "decoded 21 fields against 20 names"
        );
    }

    #[test]
    fn conversation_reproduces_the_manual_token_import_pairing() {
        // docs/protocol/token-import.md paired these by hand from the same
        // descriptor and the two helper dumps.
        let (pairs, _) = descriptor_fields(
            &entry(CONVERSATION),
            &mut helpers(&[PRESENCE_ARRAY, ID_ARRAY]),
        )
        .unwrap();
        assert_eq!(pairs.len(), 59);
        for (name, tag) in [
            ("id", 1),
            ("messages", 2),
            ("tcToken", 21),
            ("tcTokenTimestamp", 22),
            ("contactPrimaryIdentityKey", 23),
            ("tcTokenSenderTimestamp", 28),
            ("identityVerification", 63),
        ] {
            assert_eq!(number(&pairs, name), tag, "{name}");
        }
    }

    #[test]
    fn a_missing_or_foreign_helper_is_named_and_refused() {
        let error = descriptor_fields(&entry(DOCUMENT), &mut helpers(&[BIT_FIELD])).unwrap_err();
        assert_eq!(
            error,
            "objects array was passed to LX/Ayp;->A1K, whose body is not retained"
        );
        // The same helper body from another APK build is not used.
        let foreign = FILE_SHA_HELPER.replace(
            "1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c",
            "0000000000000000000000000000000000000000000000000000000000000000",
        );
        assert!(descriptor_fields(&entry(DOCUMENT), &mut helpers(&[BIT_FIELD, &foreign])).is_err());
        // Two retained copies that disagree are treated as unknown.
        let altered = FILE_SHA_HELPER.replace("fileSha256_", "otherName_");
        assert!(
            descriptor_fields(
                &entry(DOCUMENT),
                &mut helpers(&[BIT_FIELD, FILE_SHA_HELPER, &altered])
            )
            .is_err()
        );
        let error = descriptor_fields(&entry(CONVERSATION), &mut helpers(&[ID_ARRAY])).unwrap_err();
        assert_eq!(
            error,
            "objects array comes from LX/Ayl;->A1b, whose body is not retained"
        );
    }

    #[test]
    fn unwritten_slots_overwrites_and_extra_call_sites_are_refused() {
        let mut full = helpers(&[BIT_FIELD, FILE_SHA_HELPER]);
        // Replace the write of objects[5] (fileLength_) with a nop.
        let gap = DOCUMENT.replace(
            "  005e..0062 op=4d aput-object v1, v2, v0\n",
            "  005e..0062 op=00 nop\n",
        );
        assert_ne!(gap, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&gap), &mut full).unwrap_err(),
            "objects[5] is never written"
        );
        // Write objects[6] twice.
        let twice = DOCUMENT.replace("  0068..006c op=4d aput-object v1, v2, v0\n",
            "  0068..006a op=4d aput-object v1, v2, v0\n  006a..006c op=4d aput-object v1, v2, v0\n");
        assert_ne!(twice, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&twice), &mut full).unwrap_err(),
            "objects array has slot 6 written twice"
        );
        // A second newMessageInfo call site.
        let call = "invoke-static {v0, v1, v2}, Lcom/google/protobuf/GeneratedMessageLite;->newMessageInfo(";
        let line = DOCUMENT.lines().find(|l| l.contains(call)).unwrap();
        let doubled = DOCUMENT.replacen(line, &format!("{line}\n{line}"), 1);
        assert_eq!(
            descriptor_fields(&entry(&doubled), &mut full).unwrap_err(),
            "2 newMessageInfo call sites"
        );
    }

    #[test]
    fn excerpts_gaps_and_unidentified_builds_are_not_followed() {
        let mut full = helpers(&[BIT_FIELD, FILE_SHA_HELPER]);
        // An elided instruction inside the followed path.
        let gap = DOCUMENT.replace("  0058..005c op=1a const-string v1, \"fileLength_\"\n", "");
        assert_ne!(gap, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&gap), &mut full).unwrap_err(),
            "retained code is not contiguous at 0x5c"
        );
        // A helper retained from offset 2 onwards is an excerpt.
        let excerpt = FILE_SHA_HELPER.replace("  0000..0002 op=12 const/4 v0, #0x3\n", "");
        assert_ne!(excerpt, FILE_SHA_HELPER);
        assert!(
            descriptor_fields(&entry(DOCUMENT), &mut helpers(&[BIT_FIELD, &excerpt]))
                .unwrap_err()
                .contains("retained only in part")
        );
        // Neither side may match on a missing build header.
        let anonymous = |text: &str| {
            text.lines()
                .filter(|l| !l.starts_with("# APK SHA-256: "))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(
            descriptor_fields(
                &entry(&anonymous(DOCUMENT)),
                &mut helpers(&[&anonymous(BIT_FIELD), &anonymous(FILE_SHA_HELPER)])
            )
            .is_err()
        );
    }

    /// A helper source that is not the retained files, as the APK mode is.
    struct Only(Vec<Method>);

    impl HelperSource for Only {
        fn body(&mut self, _: &str, class: &str, name: &str, descriptor: &str) -> Option<Method> {
            self.0
                .iter()
                .find(|m| {
                    m.class == class
                        && m.name == name
                        && m.descriptor.as_deref() == Some(descriptor)
                })
                .cloned()
        }

        fn missing(&self) -> &'static str {
            "whose static body was not found in the APK"
        }
    }

    #[test]
    fn any_helper_source_is_followed_and_named_in_refusals() {
        let mut source = Only(parse_retained(BIT_FIELD));
        assert_eq!(
            descriptor_fields(&entry(DOCUMENT), &mut source).unwrap_err(),
            "objects array was passed to LX/Ayp;->A1K, whose static body was not found in the APK"
        );
        source.0.extend(parse_retained(FILE_SHA_HELPER));
        let (pairs, _) = descriptor_fields(&entry(DOCUMENT), &mut source).unwrap();
        assert_eq!(number(&pairs, "fileSha256"), 4);
        // A non-static call is never followed, whatever the source holds.
        let virtual_call = DOCUMENT.replace(
            "invoke-static {v2, v0}, LX/Ayp;->A1K(",
            "invoke-virtual {v2, v0}, LX/Ayp;->A1K(",
        );
        assert_ne!(virtual_call, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&virtual_call), &mut source).unwrap_err(),
            "objects array was passed to LX/Ayp;->A1K, which is not followed (invoke-virtual)"
        );
    }

    #[test]
    fn apk_methods_convert_to_the_followed_form() {
        let insn = |byte_off, width, mnemonic, annotation: &str, flow: &str| crate::xref::Insn {
            byte_off,
            op: 0,
            width,
            mnemonic,
            annotation: annotation.to_owned(),
            flow_annotation: flow.to_owned(),
            signature_annotation: None,
        };
        let dump = MethodDump {
            class_name: "LX/Ayp;".into(),
            superclass: "Ljava/lang/Object;".into(),
            method_name: "A1K".into(),
            method_proto: "VLJL".into(),
            method_signature: Ok("([Ljava/lang/Object;JLjava/lang/Object;)V".into()),
            access_flags: 0x9,
            virtual_method: false,
            registers: 6,
            insns: vec![
                insn(0, 1, "const/4", "v0, #0x3", ""),
                insn(2, 2, "move/from16", "", "v1, v20"),
                insn(6, 1, "return-void", "", ""),
            ],
            try_blocks: Vec::new(),
        };
        let method = from_dump(&dump, "apk:test");
        assert_eq!(method.param_regs, Some(4), "wide J takes two registers");
        assert_eq!(
            method.descriptor.as_deref(),
            Some("([Ljava/lang/Object;JLjava/lang/Object;)V")
        );
        assert_eq!(method.registers, 6);
        assert_eq!(method.sha256, "apk:test");
        assert_eq!(
            method.insns[1],
            Insn {
                offset: 2,
                end: 6,
                mnemonic: "move/from16".into(),
                operands: "v1, v20".into(),
            }
        );
        let instance = MethodDump {
            access_flags: 0x1,
            ..dump
        };
        assert_eq!(from_dump(&instance, "apk:test").param_regs, None);
    }

    /// A synthetic `dynamicMethod` with no switch: two-slot objects array
    /// (`bitField0_`, `value_`) and a one-field descriptor (field 5, bool with
    /// presence bit 0), with `extra` instructions spliced in before the call.
    fn synthetic(slot0: &str, slot1: &str, extra: &[&str]) -> String {
        let mut lines = vec![
            "  0000..0002 op=12 const/4 v0, #0x2".to_owned(),
            "  0002..0006 op=23 new-array v2, v0, [Ljava/lang/Object;".to_owned(),
            format!("  0006..000a op=1a const-string v4, \"{slot0}\""),
            "  000a..000c op=12 const/4 v0, #0x0".to_owned(),
            "  000c..0010 op=4d aput-object v4, v2, v0".to_owned(),
            format!("  0010..0014 op=1a const-string v4, \"{slot1}\""),
            "  0014..0016 op=12 const/4 v0, #0x1".to_owned(),
            "  0016..001a op=4d aput-object v4, v2, v0".to_owned(),
        ];
        let mut at = 0x1a;
        for insn in extra {
            let (width, text) = insn.split_once(' ').unwrap();
            let width: u32 = width.parse().unwrap();
            lines.push(format!("  {at:04x}..{:04x} {text}", at + width));
            at += width;
        }
        lines.push(format!(
            "  {at:04x}..{:04x} op=1a const-string v1, \"\\u{{1}}\\u{{1}}\\0\\u{{1}}\\u{{5}}\\u{{5}}\\u{{1}}\\0\\0\\0\\u{{5}}\u{1007}\\0\"",
            at + 4
        ));
        lines.push(format!(
            "  {:04x}..{:04x} op=62 sget-object v0, LX/T;->DEFAULT_INSTANCE:LX/T;",
            at + 4,
            at + 8
        ));
        lines.push(format!(
            "  {:04x}..{:04x} op=71 invoke-static {{v0, v1, v2}}, Lcom/google/protobuf/GeneratedMessageLite;->newMessageInfo(Lcom/google/protobuf/MessageLite;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/Object;",
            at + 8,
            at + 14
        ));
        format!(
            "# APK-derived structural disassembly: LX/T;\n# APK SHA-256: {}\n.method dynamicMethod(LLLL) flags=0x11 registers=8\n{}\n.end method\n",
            "0".repeat(64),
            lines.join("\n")
        )
    }

    #[test]
    fn synthetic_methods_decode_and_misplaced_hasbits_refuse() {
        let mut none = Helpers::default();
        let (pairs, _) =
            descriptor_fields(&entry(&synthetic("bitField0_", "value_", &[])), &mut none).unwrap();
        assert_eq!(pairs, [(5, "value".to_owned())]);
        // The descriptor has one presence word, so objects[0] must be it.
        assert_eq!(
            descriptor_fields(&entry(&synthetic("value_", "bitField0_", &[])), &mut none)
                .unwrap_err(),
            "descriptor has 1 presence words but objects does not start with 1 bitField names"
        );
    }

    #[test]
    fn an_array_escaping_into_another_array_is_refused() {
        // Review finding: objects stored into an array at an unknown index,
        // that array published to a static field, then an unfollowed call
        // that could reach it. Accepted as exact before the fix.
        let escaped = synthetic(
            "bitField0_",
            "value_",
            &[
                "2 op=12 const/4 v1, #0x1",
                "4 op=23 new-array v3, v1, [Ljava/lang/Object;",
                "4 op=4d aput-object v2, v3, v5",
                "4 op=69 sput-object v3, LX/T;->A00:[Ljava/lang/Object;",
                "6 op=71 invoke-static {}, LX/Zzz;->A01()V",
            ],
        );
        assert_eq!(
            descriptor_fields(&entry(&escaped), &mut Helpers::default()).unwrap_err(),
            "objects array escapes into another array"
        );
    }

    #[test]
    fn writes_rendered_without_registers_are_refused() {
        // Review finding: older renders print some writes without operands.
        // Skipping one leaves a stale register; here v0 would keep 4 and
        // fileLength_ would land on slot 4 (fileSha256) silently.
        let full = &mut helpers(&[BIT_FIELD, FILE_SHA_HELPER]);
        let stale = DOCUMENT.replace(
            "  005c..005e op=12 const/4 v0, #0x5\n",
            "  005c..005e op=01 move\n",
        );
        assert_ne!(stale, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&stale), full).unwrap_err(),
            "move at 0x5c is rendered without its destination register"
        );
        let unknown = DOCUMENT.replace(
            "  005c..005e op=12 const/4 v0, #0x5\n",
            "  005c..005e op=fa ?? \n",
        );
        assert!(
            descriptor_fields(&entry(&unknown), full)
                .unwrap_err()
                .contains("rendered without its destination register")
        );
    }

    #[test]
    fn helpers_are_matched_on_their_full_descriptor() {
        // Review finding: a retained overload with the same shorty (VLL) but
        // a different descriptor was followed and its name printed as exact.
        let overload = FILE_SHA_HELPER
            .replace(
                "A1K([Ljava/lang/Object;Ljava/lang/Object;)V",
                "A1K([Ljava/lang/Object;Ljava/lang/String;)V",
            )
            .replace("fileSha256_", "thumbnailHash_");
        assert_ne!(overload, FILE_SHA_HELPER);
        assert_eq!(
            descriptor_fields(&entry(DOCUMENT), &mut helpers(&[BIT_FIELD, &overload])).unwrap_err(),
            "objects array was passed to LX/Ayp;->A1K, whose body is not retained"
        );
        // A call rendered with only its shorty names no single overload.
        let shorty = DOCUMENT.replace(
            "LX/Ayp;->A1K([Ljava/lang/Object;Ljava/lang/Object;)V",
            "LX/Ayp;->A1K(VLL)",
        );
        assert_ne!(shorty, DOCUMENT);
        assert_eq!(
            descriptor_fields(&entry(&shorty), &mut helpers(&[BIT_FIELD, FILE_SHA_HELPER]))
                .unwrap_err(),
            "objects array was passed to LX/Ayp;->A1K, whose call is rendered without its full signature"
        );
        assert_eq!(
            descriptor_param_regs("(IJ[J[[Ljava/lang/String;DLX/A;)V"),
            Some(8)
        );
        assert_eq!(descriptor_param_regs("()[Ljava/lang/Object;"), Some(0));
        assert_eq!(descriptor_param_regs("(Q)V"), None);
        assert_eq!(invoke_descriptor("{v2, v0}, LX/Ayo;->A1P(VLL)"), None);
        assert_eq!(
            invoke_descriptor("{v2}, LX/6al;->A1W([Ljava/lang/Object;)V"),
            Some("([Ljava/lang/Object;)V")
        );
    }

    #[test]
    fn each_method_takes_the_header_above_it() {
        let two = format!(
            "{BIT_FIELD}\n{}",
            FILE_SHA_HELPER.replace(
                "1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c",
                "1111111111111111111111111111111111111111111111111111111111111111"
            )
        );
        let methods = parse_retained(&two);
        assert_eq!(methods.len(), 2);
        assert_eq!(
            (methods[0].class.as_str(), methods[0].name.as_str()),
            ("LX/6al;", "A1W")
        );
        assert_eq!(
            (methods[1].class.as_str(), methods[1].name.as_str()),
            ("LX/Ayp;", "A1K")
        );
        assert!(methods[1].sha256.starts_with("1111"));
        assert_eq!(
            methods[1].descriptor.as_deref(),
            Some("([Ljava/lang/Object;Ljava/lang/Object;)V")
        );
    }

    #[test]
    fn the_default_helper_root_must_be_the_bundle_tree() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("descriptor.txt");
        std::fs::write(&file, DOCUMENT).unwrap();
        let error = run_fields(&file, None, false).unwrap_err();
        assert!(error.ends_with("pass --helpers"), "{error}");
    }

    #[test]
    fn operands_and_switches_parse() {
        assert_eq!(operand_regs("v0, v2, v1"), [0, 2, 1]);
        assert_eq!(operand_regs("{v2..v4}, LX/A;->b(LLL)V"), [2, 3, 4]);
        assert_eq!(operand_regs("v1, \"v9_\""), [1]);
        assert_eq!(operand_regs("v0, LX/BZc;->DEFAULT_INSTANCE:LX/BZc;"), [0]);
        assert_eq!(literal_int("v0, #0x72"), Some(0x72));
        assert_eq!(literal_int("v0, #0xff (-1)"), Some(-1));
        assert_eq!(
            case_targets("v2, payload@0x5dc, cases=[0:@0x1c, 2:@0x2e], default@0x12").unwrap(),
            [0x1c, 0x2e]
        );
        assert_eq!(
            invoke_target("{v2, v0}, LX/Ayo;->A1P(VLL)"),
            Some(("LX/Ayo;", "A1P"))
        );
    }
}
