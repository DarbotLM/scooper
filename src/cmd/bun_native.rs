use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::Path,
};

use anyhow::{anyhow, bail, Context as _};
use boa_engine::{
    js_string, object::FunctionObjectBuilder, object::ObjectInitializer, property::Attribute,
    Context, JsArgs, JsNativeError, JsResult, JsString, JsValue, NativeFunction, Source,
};

const USAGE: &str = "scooper bun --native -e|--eval <JavaScript>\n\
    scooper bun --native -p|--print <JavaScript>\n\
    scooper bun --native run <script.js|->";

// Work in JavaScript UTF-16 code units so unpaired surrogates survive unchanged.
fn escape_html(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let input = args.get_or_undefined(0).to_string(ctx)?;
    let mut output = Vec::new();
    for unit in input.iter() {
        let entity = match unit {
            0x22 => "&quot;",
            0x26 => "&amp;",
            0x27 => "&#x27;",
            0x3c => "&lt;",
            0x3e => "&gt;",
            _ => {
                output.push(unit);
                continue;
            }
        };
        output.extend(entity.encode_utf16());
    }
    Ok(JsString::from(output.as_slice()).into())
}

fn display(value: &JsValue, ctx: &mut Context) -> JsResult<String> {
    if let Some(symbol) = value.as_symbol() {
        return Ok(symbol.descriptive_string().to_std_string_lossy());
    }
    let mut text = value.to_string(ctx)?.to_std_string_lossy();
    if value.is_bigint() {
        text.push('n');
    }
    Ok(text)
}

fn console_line(mut output: impl Write, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let fields = args
        .iter()
        .map(|value| display(value, ctx))
        .collect::<JsResult<Vec<_>>>()?;
    writeln!(output, "{}", fields.join(" "))
        .map_err(|error| JsNativeError::error().with_message(error.to_string()))?;
    Ok(JsValue::undefined())
}

fn install_globals(ctx: &mut Context) -> JsResult<()> {
    let escape = FunctionObjectBuilder::new(ctx.realm(), NativeFunction::from_fn_ptr(escape_html))
        .name(js_string!("escapeHTML"))
        .length(2)
        .build();
    let bun = ObjectInitializer::new(ctx)
        .property(
            js_string!("escapeHTML"),
            escape,
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .build();
    ctx.register_global_property(js_string!("Bun"), bun, Attribute::ENUMERABLE)?;
    let console = ObjectInitializer::new(ctx)
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| console_line(io::stdout(), args, ctx)),
            js_string!("log"),
            0,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| console_line(io::stderr(), args, ctx)),
            js_string!("error"),
            0,
        )
        .build();
    ctx.register_global_property(js_string!("console"), console, Attribute::all())?;
    Ok(())
}

pub(super) fn run(args: &[OsString]) -> crate::Result<()> {
    if matches!(args, [help] if help == "-h" || help == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let [mode, argument] = args else {
        bail!("{USAGE}")
    };
    let mode = mode.to_str().unwrap_or("");
    let code = match mode {
        "-e" | "--eval" | "-p" | "--print" => argument
            .to_str()
            .context("JavaScript source must be valid Unicode")?
            .to_owned(),
        "run" if argument == "-" => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            text
        }
        "run" => fs::read_to_string(argument)
            .with_context(|| format!("Could not read {}", Path::new(argument).display()))?,
        _ => bail!("{USAGE}"),
    };
    let mut ctx = Context::default();
    let result: JsResult<()> = (|| {
        install_globals(&mut ctx)?;
        let source = Source::from_bytes(&code);
        let value = if mode == "run" && argument != "-" {
            ctx.eval(source.with_path(Path::new(argument)))?
        } else {
            ctx.eval(source)?
        };
        ctx.run_jobs()?;
        if matches!(mode, "-p" | "--print") {
            console_line(io::stdout(), &[value], &mut ctx)?;
        }
        Ok(())
    })();
    result.map_err(|error| anyhow!("{error}"))
}
