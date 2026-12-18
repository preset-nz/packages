use std::fmt;

/// How a stroke ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Butt,
    Round,
    Square,
}

/// How a stroke turns a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// A stroke's look beyond width and colour. Lengths are in page units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StrokeStyle {
    /// `None` falls back to [`crate::Canvas::line_width`].
    pub width: Option<f32>,
    /// Alternating on and off lengths; `None` is a solid line. An odd count is
    /// repeated, as in SVG.
    pub dash: Option<Vec<f32>>,
    /// Where in the dash pattern the line starts.
    pub offset: f32,
    pub cap: Cap,
    pub join: Join,
}

/// Points with columns of attributes. Every column is optional; when present it
/// has one entry per point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointSet {
    pub xy: Vec<[f32; 2]>,
    pub id: Vec<u32>,
    /// Diameter in page units. Absent means 1.
    pub size: Option<Vec<f32>>,
    /// Radians, clockwise on a y-down page. Turns a streak or a sprite; a dot
    /// and a puff ignore it.
    pub angle: Option<Vec<f32>>,
    /// Straight RGB, 0 to 1. Absent means the canvas colour.
    pub colour: Option<Vec<[f32; 3]>>,
    /// 0 to 1. Absent means 1.
    pub opacity: Option<Vec<f32>>,
    /// 0 to 1, read through the canvas's palette when there is no `colour`.
    /// Outside 0 to 1 is clamped, not refused.
    pub value: Option<Vec<f32>>,
    /// Which sprite to stamp: 0 to 3 are the [`crate::Builtin`] marks, the
    /// canvas's own sprites follow from 4. Absent means the dot.
    pub sprite: Option<Vec<u32>>,
}

impl PointSet {
    /// Points at `xy` with ids 0, 1, 2 and so on, and no columns.
    pub fn new(xy: Vec<[f32; 2]>) -> Self {
        let id = (0..xy.len() as u32).collect();
        PointSet {
            xy,
            id,
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.xy.len()
    }

    pub fn is_empty(&self) -> bool {
        self.xy.is_empty()
    }

    /// Every column present has one entry per point.
    pub fn validate(&self) -> Result<(), GeometryError> {
        let n = self.xy.len();
        check("id", self.id.len(), n)?;
        check_opt("size", &self.size, n)?;
        check_opt("angle", &self.angle, n)?;
        check_opt("colour", &self.colour, n)?;
        check_opt("opacity", &self.opacity, n)?;
        check_opt("value", &self.value, n)?;
        check_opt("sprite", &self.sprite, n)
    }
}

/// Polylines. `xy` holds every vertex; line `i` is `starts[i]..starts[i + 1]`,
/// and the last line runs to the end of `xy`. Per-line columns have one entry
/// per line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineSet {
    pub xy: Vec<[f32; 2]>,
    pub starts: Vec<u32>,
    /// Page units. Beats the stroke's width.
    pub width: Option<Vec<f32>>,
    pub colour: Option<Vec<[f32; 3]>>,
    pub opacity: Option<Vec<f32>>,
    /// Index into `strokes` per line; a negative or out-of-range index is no style.
    pub stroke: Option<Vec<i32>>,
    pub strokes: Vec<StrokeStyle>,
}

impl LineSet {
    /// One line per polyline, no columns.
    pub fn from_polylines<I, P>(lines: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: AsRef<[[f32; 2]]>,
    {
        let mut set = LineSet::default();
        for line in lines {
            set.starts.push(set.xy.len() as u32);
            set.xy.extend_from_slice(line.as_ref());
        }
        set
    }

    /// The number of lines.
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// The vertices of line `i`, empty when `starts` is malformed there.
    pub fn line(&self, i: usize) -> &[[f32; 2]] {
        let Some(&a) = self.starts.get(i) else {
            return &[];
        };
        let b = self
            .starts
            .get(i + 1)
            .map_or(self.xy.len(), |&b| b as usize);
        self.xy.get(a as usize..b).unwrap_or(&[])
    }

    /// `starts` rises and stays inside `xy`, and every column present has one
    /// entry per line.
    pub fn validate(&self) -> Result<(), GeometryError> {
        let n = self.starts.len();
        let rises = self.starts.windows(2).all(|w| w[0] <= w[1]);
        let inside = self
            .starts
            .last()
            .is_none_or(|&s| s as usize <= self.xy.len());
        if !rises || !inside {
            return Err(GeometryError::BadStarts);
        }
        check_opt("width", &self.width, n)?;
        check_opt("colour", &self.colour, n)?;
        check_opt("opacity", &self.opacity, n)?;
        check_opt("stroke", &self.stroke, n)
    }
}

/// Closed paths. `xy` holds every vertex; contour `c` is
/// `contours[c]..contours[c + 1]`, and shape `i` is the contours
/// `starts[i]..starts[i + 1]`. Both arrays carry their end, so a set of `n`
/// shapes has `n + 1` entries in `starts`, and an empty set has none. A contour
/// is closed implicitly: don't repeat its first vertex. Per-shape columns have
/// one entry per shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeSet {
    pub xy: Vec<[f32; 2]>,
    /// The first vertex of each contour, then `xy.len()`.
    pub contours: Vec<u32>,
    /// The first contour of each shape, then the contour count.
    pub starts: Vec<u32>,
    /// Straight RGB, 0 to 1. Absent means the canvas colour.
    pub fill: Option<Vec<[f32; 3]>>,
    /// 0 to 1; 0 draws no fill. Absent means 1.
    pub fill_opacity: Option<Vec<f32>>,
    /// Index into `strokes` per shape; a negative or out-of-range index draws
    /// no outline. Absent means no outlines.
    pub stroke: Option<Vec<i32>>,
    /// Straight RGB, 0 to 1. Absent means the canvas colour.
    pub stroke_colour: Option<Vec<[f32; 3]>>,
    /// 0 to 1, for fill and outline together. Absent means 1.
    pub opacity: Option<Vec<f32>>,
    pub strokes: Vec<StrokeStyle>,
}

impl ShapeSet {
    /// One shape per list of contours, no columns.
    pub fn from_contours<I, S, C>(shapes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: IntoIterator<Item = C>,
        C: AsRef<[[f32; 2]]>,
    {
        let mut set = ShapeSet::default();
        for shape in shapes {
            set.starts.push(set.contours.len() as u32);
            for contour in shape {
                set.contours.push(set.xy.len() as u32);
                set.xy.extend_from_slice(contour.as_ref());
            }
        }
        if !set.starts.is_empty() {
            set.starts.push(set.contours.len() as u32);
            set.contours.push(set.xy.len() as u32);
        }
        set
    }

    /// The number of shapes.
    pub fn len(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The vertices of every contour of shape `i`, empty where `starts` or
    /// `contours` is malformed.
    pub fn contours_of(&self, i: usize) -> impl Iterator<Item = &[[f32; 2]]> {
        let range = match (self.starts.get(i), self.starts.get(i + 1)) {
            (Some(&a), Some(&b)) if a <= b => a as usize..b as usize,
            _ => 0..0,
        };
        range.filter_map(move |c| {
            let a = *self.contours.get(c)? as usize;
            let b = *self.contours.get(c + 1)? as usize;
            self.xy.get(a..b)
        })
    }

    /// `contours` and `starts` rise and stay inside what they index, each
    /// ending on its end, and every column present has one entry per shape.
    pub fn validate(&self) -> Result<(), GeometryError> {
        if self.starts.is_empty() {
            return if self.xy.is_empty() && self.contours.is_empty() {
                Ok(())
            } else {
                Err(GeometryError::BadStarts)
            };
        }
        let rises = |v: &[u32]| v.windows(2).all(|w| w[0] <= w[1]);
        let ends = |v: &[u32], n: usize| v.last().is_some_and(|&s| s as usize == n);
        let contour_count = self.contours.len().saturating_sub(1);
        if !rises(&self.contours)
            || !rises(&self.starts)
            || !ends(&self.contours, self.xy.len())
            || !ends(&self.starts, contour_count)
        {
            return Err(GeometryError::BadStarts);
        }
        let n = self.len();
        check_opt("fill", &self.fill, n)?;
        check_opt("fill_opacity", &self.fill_opacity, n)?;
        check_opt("stroke", &self.stroke, n)?;
        check_opt("stroke_colour", &self.stroke_colour, n)?;
        check_opt("opacity", &self.opacity, n)
    }
}

/// What a script returns: named sets, kept in the order they were added. Shapes
/// draw first, then lines, then points, each in this order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub points: Vec<(String, PointSet)>,
    pub lines: Vec<(String, LineSet)>,
    pub shapes: Vec<(String, ShapeSet)>,
}

impl Geometry {
    pub fn validate(&self) -> Result<(), GeometryError> {
        self.points.iter().try_for_each(|(_, p)| p.validate())?;
        self.lines.iter().try_for_each(|(_, l)| l.validate())?;
        self.shapes.iter().try_for_each(|(_, s)| s.validate())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeometryError {
    /// A column's length differs from its set's count.
    ColumnLength {
        column: &'static str,
        expected: usize,
        found: usize,
    },
    /// `starts` or `contours` falls, or doesn't end where its target does.
    BadStarts,
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeometryError::ColumnLength {
                column,
                expected,
                found,
            } => {
                write!(
                    f,
                    "column {column} has {found} entries, expected {expected}"
                )
            }
            GeometryError::BadStarts => write!(f, "starts fall or run past what they index"),
        }
    }
}

impl std::error::Error for GeometryError {}

fn check(column: &'static str, found: usize, expected: usize) -> Result<(), GeometryError> {
    if found == expected {
        Ok(())
    } else {
        Err(GeometryError::ColumnLength {
            column,
            expected,
            found,
        })
    }
}

fn check_opt<T>(column: &'static str, v: &Option<Vec<T>>, n: usize) -> Result<(), GeometryError> {
    v.as_ref().map_or(Ok(()), |v| check(column, v.len(), n))
}
