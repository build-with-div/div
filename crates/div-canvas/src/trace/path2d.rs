//! `Path2D` lines of the trace format, and the context calls that take a
//! `Path2D` argument.
//!
//! - `{"path2d": name}` creates `new Path2D()`, and with `"from": other`
//!   creates `new Path2D(other)`; `"d": string` supplies SVG path data;
//! - `{"path2d": name, "call": method, "args": [...]}` calls a `CanvasPath`
//!   method or `addPath` on it, observed only if it throws;
//! - `{"path2d": name}` as an argument passes a kept path, and a
//!   `DOMMatrix2DInit` is an object with any of `a` to `f` and `m11` to
//!   `m42`.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::{from_result, number, round_rect_radii, CallResult};
use crate::{CanvasRenderingContext2D, DomMatrix2DInit, FillRule, Path2D};

/// A `path2d` line. The outer error is a bad trace line.
pub(super) fn path_line(
    entry: &Map<String, Value>,
    name: &str,
    paths: &mut BTreeMap<String, Path2D>,
    observations: &mut Vec<Value>,
) -> Result<(), String> {
    let Some(method) = entry.get("call").and_then(Value::as_str) else {
        let path = match (entry.get("from"), entry.get("d")) {
            (None, None) => Path2D::new(),
            (None, Some(d)) => {
                Path2D::from_svg_path_data(d.as_str().ok_or("path2d: d is not a string")?)
            }
            (Some(_), Some(_)) => return Err("path2d: specify either from or d".into()),
            (Some(from), None) => {
                let from = from.as_str().ok_or("path2d: from is not a name")?;
                Path2D::from_path(kept(paths, from)?)
            }
        };
        paths.insert(name.to_string(), path);
        return Ok(());
    };
    let args = entry
        .get("args")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let result = if method == "addPath" {
        // The source may be this path: add a copy of it.
        let source = kept(paths, path_arg(&args, 0, method)?)?.clone();
        let transform = match args.get(1) {
            None | Some(Value::Null) => DomMatrix2DInit::default(),
            Some(v) => matrix_init(v)?,
        };
        let path = paths
            .get_mut(name)
            .ok_or_else(|| format!("unknown path2d {name}"))?;
        from_result(path.add_path(&source, &transform))
    } else {
        let path = paths
            .get_mut(name)
            .ok_or_else(|| format!("unknown path2d {name}"))?;
        path_call(path, method, &args)?
    };
    if let CallResult::Throw(e) = result {
        observations.push(json!({"path2d": name, "call": method, "throws": e.name()}));
    }
    Ok(())
}

/// A context call whose first argument is a kept `Path2D`, or `None` for
/// any other call.
pub(super) fn context_call(
    ctx: &mut CanvasRenderingContext2D,
    name: &str,
    args: &[Value],
    paths: &BTreeMap<String, Path2D>,
) -> Result<Option<CallResult>, String> {
    let Some(path_name) = args.first().and_then(|v| v.get("path2d")) else {
        return Ok(None);
    };
    let path_name = path_name.as_str().ok_or("path2d argument is not a name")?;
    let path = kept(paths, path_name)?;
    let n = |i: usize| -> Result<f64, String> {
        args.get(i)
            .and_then(number)
            .ok_or_else(|| format!("{name}: argument {i} is not a number"))
    };
    let rule = |i: usize| -> Result<FillRule, String> {
        match args.get(i) {
            None => Ok(FillRule::NonZero),
            Some(v) => v
                .as_str()
                .and_then(FillRule::parse)
                .ok_or_else(|| format!("{name}: bad fill rule {v}")),
        }
    };
    Ok(Some(match name {
        "fill" => {
            ctx.fill_path2d(path, rule(1)?);
            CallResult::Void
        }
        "stroke" => {
            ctx.stroke_path2d(path);
            CallResult::Void
        }
        "clip" => {
            ctx.clip_path2d(path, rule(1)?);
            CallResult::Void
        }
        "isPointInPath" => CallResult::Return(Value::Bool(ctx.is_point_in_path_path2d(
            path,
            n(1)?,
            n(2)?,
            rule(3)?,
        ))),
        "isPointInStroke" => CallResult::Return(Value::Bool(ctx.is_point_in_stroke_path2d(
            path,
            n(1)?,
            n(2)?,
        ))),
        other => return Err(format!("{other} does not take a Path2D")),
    }))
}

fn kept<'a>(paths: &'a BTreeMap<String, Path2D>, name: &str) -> Result<&'a Path2D, String> {
    paths
        .get(name)
        .ok_or_else(|| format!("unknown path2d {name}"))
}

fn path_arg<'a>(args: &'a [Value], i: usize, method: &str) -> Result<&'a str, String> {
    args.get(i)
        .and_then(|v| v.get("path2d"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{method}: argument {i} is not a kept Path2D"))
}

/// A `DOMMatrix2DInit` object.
pub(super) fn matrix_init(value: &Value) -> Result<DomMatrix2DInit, String> {
    let object = value
        .as_object()
        .ok_or("addPath: transform is not an object")?;
    let mut init = DomMatrix2DInit::default();
    for (key, v) in object {
        let v = Some(number(v).ok_or_else(|| format!("addPath: {key} is not a number"))?);
        match key.as_str() {
            "a" => init.a = v,
            "b" => init.b = v,
            "c" => init.c = v,
            "d" => init.d = v,
            "e" => init.e = v,
            "f" => init.f = v,
            "m11" => init.m11 = v,
            "m12" => init.m12 = v,
            "m21" => init.m21 = v,
            "m22" => init.m22 = v,
            "m41" => init.m41 = v,
            "m42" => init.m42 = v,
            other => return Err(format!("addPath: unsupported member {other}")),
        }
    }
    Ok(init)
}

/// A `CanvasPath` method on a `Path2D`.
fn path_call(path: &mut Path2D, name: &str, args: &[Value]) -> Result<CallResult, String> {
    let n = |i: usize| -> Result<f64, String> {
        args.get(i)
            .and_then(number)
            .ok_or_else(|| format!("{name}: argument {i} is not a number"))
    };
    let flag = |i: usize| -> bool { args.get(i).and_then(Value::as_bool).unwrap_or(false) };
    let p = path.path();
    Ok(match name {
        "closePath" => {
            p.close_path();
            CallResult::Void
        }
        "moveTo" => {
            p.move_to(n(0)?, n(1)?);
            CallResult::Void
        }
        "lineTo" => {
            p.line_to(n(0)?, n(1)?);
            CallResult::Void
        }
        "quadraticCurveTo" => {
            p.quadratic_curve_to(n(0)?, n(1)?, n(2)?, n(3)?);
            CallResult::Void
        }
        "bezierCurveTo" => {
            p.bezier_curve_to(n(0)?, n(1)?, n(2)?, n(3)?, n(4)?, n(5)?);
            CallResult::Void
        }
        "arcTo" => from_result(p.arc_to(n(0)?, n(1)?, n(2)?, n(3)?, n(4)?)),
        "arc" => from_result(p.arc(n(0)?, n(1)?, n(2)?, n(3)?, n(4)?, flag(5))),
        "ellipse" => {
            from_result(p.ellipse(n(0)?, n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?, flag(7)))
        }
        "rect" => {
            p.rect(n(0)?, n(1)?, n(2)?, n(3)?);
            CallResult::Void
        }
        "roundRect" => {
            let radii = round_rect_radii(args.get(4)).ok_or("roundRect: bad radii")?;
            from_result(p.round_rect(n(0)?, n(1)?, n(2)?, n(3)?, &radii))
        }
        other => return Err(format!("unsupported Path2D call {other}")),
    })
}
