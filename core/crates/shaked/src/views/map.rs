//! A map panel's layers: points where their docs' `lat` and `lon` say, and paths from one point
//! to another (a doc's origin and destination keys joined on a points layer, or the way it takes
//! as a list of points), with the times a moving path departs and arrives so the renderer places
//! it by the world clock.

use std::collections::HashMap;

use serde_json::{json, Map, Value};
use shakedown_project::format::{Field, Find, Layer, MapPanel, PathLayer, PointsLayer};

use super::eval::{toned, Ctx};
use super::query::{first_of, time_ms};

/// The docs a layer draws.
pub(super) fn data(layer: &Layer) -> &Find {
    match layer {
        Layer::Points(p) => &p.data,
        Layer::Arcs(p) | Layer::Moving(p) => &p.data,
    }
}

/// A point's position, `(lat, lon)`.
type Position = (f64, f64);

/// The positions of a points layer's keys.
type Positions = HashMap<String, Position>;

/// A field as a join key: text as it is, anything else as JSON.
fn key_of(doc: &Value, field: &Field) -> Option<String> {
    match first_of(doc, field)? {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn label(doc: &Value, field: &Option<Field>) -> Value {
    field
        .as_ref()
        .and_then(|f| first_of(doc, f))
        .cloned()
        .unwrap_or(Value::Null)
}

/// A points layer's `{columns, rows}`, and its keys' positions.
fn points(ctx: &Ctx, l: &PointsLayer) -> Result<(Value, Positions), String> {
    let mut rows = vec![];
    let mut at = Positions::new();
    for (_, doc) in super::query::found(ctx.docs, &l.data, ctx_part(ctx))? {
        let found = (
            key_of(doc, &l.key),
            first_of(doc, &l.lat),
            first_of(doc, &l.lon),
        );
        let (Some(key), Some(lat), Some(lon)) = found else {
            continue;
        };
        let (Some(lat), Some(lon)) = (lat.as_f64(), lon.as_f64()) else {
            continue;
        };
        let mut row = vec![json!(key), label(doc, &l.label), json!(lat), json!(lon)];
        row.extend(toned(ctx, l.style.as_deref(), doc)?);
        rows.push(Value::Array(row));
        at.insert(key, (lat, lon));
    }
    let columns = json!(["key", "label", "lat", "lon", "tone", "chip"]);
    Ok((json!({"columns": columns, "rows": rows}), at))
}

fn ctx_part<'a>(ctx: &'a Ctx) -> &'a str {
    ctx.view.part.as_deref().unwrap_or("")
}

fn time_of(doc: &Value, field: &Option<Field>) -> Value {
    let t = field
        .as_ref()
        .and_then(|f| first_of(doc, f))
        .and_then(time_ms);
    json!(t)
}

/// A list of `[lat, lon]` (or `{lat, lon}`) points, rounded to about a metre; None unless at
/// least two are readable.
fn path_of(doc: &Value, field: &Option<Field>) -> Option<Vec<Position>> {
    let list = first_of(doc, field.as_ref()?)?.as_array()?;
    let point = |p: &Value| -> Option<Position> {
        match p {
            Value::Array(a) if a.len() >= 2 => Some((a[0].as_f64()?, a[1].as_f64()?)),
            Value::Object(o) => Some((o.get("lat")?.as_f64()?, o.get("lon")?.as_f64()?)),
            _ => None,
        }
    };
    let pts: Vec<Position> = list.iter().filter_map(point).collect();
    (pts.len() >= 2).then_some(pts)
}

fn round5(x: f64) -> f64 {
    (x * 1e5).round() / 1e5
}

/// A path as the row sends it: `[[lat, lon], ...]`, to about a metre.
fn drawn(path: &[Position]) -> Value {
    let pts = path.iter().map(|(a, b)| json!([round5(*a), round5(*b)]));
    Value::Array(pts.collect())
}

/// A doc's own `lat` and `lon`.
fn own_position(doc: &Value, l: &PathLayer) -> Option<Position> {
    let lat = first_of(doc, l.lat.as_ref()?)?.as_f64()?;
    let lon = first_of(doc, l.lon.as_ref()?)?.as_f64()?;
    Some((lat, lon))
}

/// A doc's two ends: its joins, else its path's ends, else its own position (both ends there: it
/// stands still). None when it has neither (or a join names a key the points layer lacks).
fn ends_of(
    doc: &Value,
    l: &PathLayer,
    known: &HashMap<String, Positions>,
    path: Option<&Vec<Position>>,
) -> Option<(Position, Position)> {
    let end = |join: &Option<shakedown_project::format::Join>| {
        let join = join.as_ref()?;
        known
            .get(&join.layer)?
            .get(&key_of(doc, &join.field)?)
            .copied()
    };
    if l.origin.is_some() {
        return Some((end(&l.origin)?, end(&l.dest)?));
    }
    match (path, own_position(doc, l)) {
        (Some(p), _) => Some((p[0], p[p.len() - 1])),
        (None, Some(at)) => Some((at, at)),
        (None, None) => None,
    }
}

/// A path layer's `{columns, rows}`, with each doc's path (or null) last; docs without ends are
/// left out.
fn paths(ctx: &Ctx, l: &PathLayer, known: &HashMap<String, Positions>) -> Result<Value, String> {
    let mut rows = vec![];
    for (key, doc) in super::query::found(ctx.docs, &l.data, ctx_part(ctx))? {
        let path = path_of(doc, &l.path);
        let Some((o, d)) = ends_of(doc, l, known, path.as_ref()) else {
            continue;
        };
        let mut row = vec![json!(key), label(doc, &l.label), json!(o.0), json!(o.1)];
        row.extend([d.0, d.1].map(|x| json!(x)));
        row.extend([time_of(doc, &l.depart), time_of(doc, &l.arrive)]);
        row.extend(toned(ctx, l.style.as_deref(), doc)?);
        row.push(path.map_or(Value::Null, |p| drawn(&p)));
        rows.push(Value::Array(row));
    }
    let columns = [
        "key", "label", "olat", "olon", "dlat", "dlon", "depart", "arrive", "tone", "chip", "path",
    ];
    Ok(json!({"columns": columns, "rows": rows}))
}

/// `{layers: {id: {columns, rows}}}`: points layers first, so paths can join on them.
pub(super) fn map(ctx: &Ctx, p: &MapPanel) -> Result<Value, String> {
    let mut layers = Map::new();
    let mut known = HashMap::new();
    for l in &p.layers {
        if let Layer::Points(pl) = l {
            let (drawn, at) = points(ctx, pl)?;
            layers.insert(pl.id.clone(), drawn);
            known.insert(pl.id.clone(), at);
        }
    }
    for l in &p.layers {
        if let Layer::Arcs(pl) | Layer::Moving(pl) = l {
            layers.insert(pl.id.clone(), paths(ctx, pl, &known)?);
        }
    }
    Ok(json!({"layers": layers}))
}
