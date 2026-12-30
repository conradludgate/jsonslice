use super::{read, Value};
use core::ops::Range;

pub(super) const PAIR: u8 = 0xc0;
pub(super) const FULL_UINT: u8 = 136;

#[derive(Clone, Copy, Debug)]
enum Layout {
    Uniform { tag: u8, stride: usize },
    Pair { split: usize, tags: u8 },
    Indexed { width: u8, offsets: usize },
}

/// Borrowed view of a validated array. Only indexed arrays carry an offset table.
#[derive(Clone, Copy, Debug)]
pub struct Array<'a> {
    body: &'a [u8],
    n: usize,
    layout: Layout,
}

// W = 0 denotes a fixed stride, W = 9 a pair. Dispatch once for a whole fold.
macro_rules! dispatch {
    ($layout:expr, $apply:ident) => {
        match $layout {
            Layout::Uniform { stride, tag } => $apply!(0, stride, tag),
            Layout::Pair { split, tags } => $apply!(9, split, tags),
            Layout::Indexed { width, offsets } => match width {
                1 => $apply!(1, offsets, 0),
                2 => $apply!(2, offsets, 0),
                3 => $apply!(3, offsets, 0),
                4 => $apply!(4, offsets, 0),
                5 => $apply!(5, offsets, 0),
                6 => $apply!(6, offsets, 0),
                7 => $apply!(7, offsets, 0),
                8 => $apply!(8, offsets, 0),
                _ => unreachable!(),
            },
        }
    };
}
impl<'a> Array<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        let Some((&d, body)) = data.split_last() else {
            return Self {
                body: data,
                n: 0,
                layout: Layout::Uniform { stride: 0, tag: 0 },
            };
        };
        if d >= PAIR {
            let mut it = body.iter().rev().copied();
            let distance = super::parse::take(&mut it);
            let body = &body[..it.len()];
            let shorter = (distance >> 1) as usize;
            let split = if distance & 1 == 0 {
                shorter
            } else {
                body.len() - shorter
            };
            return Self {
                body,
                n: 2,
                layout: Layout::Pair { split, tags: d },
            };
        }
        if d == FULL_UINT {
            return Self {
                body,
                n: body.len() / 8,
                layout: Layout::Uniform {
                    stride: 8,
                    tag: super::INT,
                },
            };
        }
        if d & 0xc0 != 0 {
            let stride = if d & 128 != 0 {
                body.len()
            } else {
                usize::from((d >> 3) & 7)
            };
            let n = if d & 128 != 0 {
                1
            } else {
                body.len()
                    .checked_div(stride)
                    .unwrap_or_else(|| read(body) as usize)
            };
            return Self {
                body,
                n,
                layout: Layout::Uniform { stride, tag: d & 7 },
            };
        }
        let width = (d & 7) + 1;
        let (body, count) = body.split_at(body.len() - 1 - usize::from(d >> 3));
        let n = read(count) as usize;
        Self {
            body,
            n,
            layout: Layout::Indexed {
                width,
                offsets: body.len() - n * usize::from(width),
            },
        }
    }
    pub fn len(self) -> usize {
        self.n
    }
    pub fn is_empty(self) -> bool {
        self.n == 0
    }
    #[inline]
    pub fn get(self, i: usize) -> Option<Value<'a>> {
        if i >= self.n {
            return None;
        }
        macro_rules! load {
            ($w:literal,$base:expr,$tag:expr) => {
                self.element::<$w>($base, $tag, i)
            };
        }
        Some(dispatch!(self.layout, load))
    }
    #[inline(always)]
    fn element<const W: usize>(self, base: usize, tag: u8, i: usize) -> Value<'a> {
        if W == 9 {
            return if i == 0 {
                Value {
                    tag: (tag >> 3) & 7,
                    data: &self.body[..base],
                }
            } else {
                Value {
                    tag: tag & 7,
                    data: &self.body[base..],
                }
            };
        }
        if W == 0 {
            let start = i * base;
            return Value {
                tag,
                data: &self.body[start..start + base],
            };
        }
        let pos = base + i * W;
        let start = if i == 0 {
            0
        } else {
            (read(&self.body[pos - W..pos]) >> 3) as usize
        };
        let end = read(&self.body[pos..pos + W]);
        Value {
            tag: end as u8 & 7,
            data: &self.body[start..(end >> 3) as usize],
        }
    }
    #[inline]
    pub fn iter(self) -> impl DoubleEndedIterator<Item = Value<'a>> + ExactSizeIterator + 'a {
        Elements {
            array: self,
            range: 0..self.n,
        }
    }
}
struct Elements<'a> {
    array: Array<'a>,
    range: Range<usize>,
}
impl<'a> Iterator for Elements<'a> {
    type Item = Value<'a>;
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.array.get(self.range.next()?)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
    #[inline]
    fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, mut f: F) -> B {
        macro_rules! fold_width {
            ($w:literal,$base:expr,$tag:expr) => {
                self.range
                    .fold(init, |b, i| f(b, self.array.element::<$w>($base, $tag, i)))
            };
        }
        dispatch!(self.array.layout, fold_width)
    }
}
impl DoubleEndedIterator for Elements<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.array.get(self.range.next_back()?)
    }
}
impl ExactSizeIterator for Elements<'_> {}
