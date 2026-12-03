use std::mem;

/// Lazy validity bitmap storing 1 bit per row only after the first NULL value appears.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NullBitmap {
    words: Option<Vec<u64>>,
    len: usize,
}

impl NullBitmap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_raw(words: Option<Vec<u64>>, len: usize) -> Self {
        Self { words, len }
    }

    #[inline]
    pub fn words(&self) -> Option<&[u64]> {
        self.words.as_deref()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn has_nulls(&self) -> bool {
        self.words.is_some()
    }

    #[inline]
    pub fn push(&mut self, valid: bool) {
        let idx = self.len;
        if let Some(ref mut words) = self.words {
            let word_idx = idx >> 6;
            if word_idx >= words.len() {
                words.push(u64::MAX);
            }
            if !valid {
                if let Some(w) = words.get_mut(word_idx) {
                    *w &= !(1u64 << (idx & 63));
                }
            }
        } else if !valid {
            let word_count = (idx >> 6) + 1;
            let mut words = vec![u64::MAX; word_count];
            if let Some(w) = words.get_mut(idx >> 6) {
                *w &= !(1u64 << (idx & 63));
            }
            self.words = Some(words);
        }
        self.len = idx + 1;
    }

    #[inline]
    pub fn is_null(&self, idx: usize) -> bool {
        if idx >= self.len {
            return true;
        }
        let Some(ref words) = self.words else {
            return false;
        };
        let Some(&word) = words.get(idx >> 6) else {
            return true;
        };
        (word & (1u64 << (idx & 63))) == 0
    }

    pub fn shrink_to_fit(&mut self) {
        if let Some(ref mut words) = self.words {
            words.shrink_to_fit();
        }
    }

    pub fn heap_bytes(&self) -> usize {
        self.words
            .as_ref()
            .map_or(0, |w| w.capacity() * mem::size_of::<u64>())
    }
}

/// Compact 8-byte/row `i64` column paired with a lazy `NullBitmap`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Int64Column {
    values: Vec<i64>,
    nulls: NullBitmap,
}

impl Int64Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            values: Vec::with_capacity(cap),
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(values: Vec<i64>, nulls: NullBitmap) -> Self {
        Self { values, nulls }
    }

    #[inline]
    pub fn push(&mut self, v: Option<i64>) {
        match v {
            Some(n) => {
                self.values.push(n);
                self.nulls.push(true);
            }
            None => {
                self.values.push(0);
                self.nulls.push(false);
            }
        }
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<i64> {
        if self.nulls.is_null(row) {
            None
        } else {
            self.values.get(row).copied()
        }
    }

    #[inline]
    pub fn is_null(&self, row: usize) -> bool {
        self.nulls.is_null(row)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    #[inline]
    pub fn values(&self) -> &[i64] {
        &self.values
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    pub fn shrink_to_fit(&mut self) {
        self.values.shrink_to_fit();
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.values.capacity() * mem::size_of::<i64>() + self.nulls.heap_bytes()
    }
}

impl FromIterator<Option<i64>> for Int64Column {
    fn from_iter<T: IntoIterator<Item = Option<i64>>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut col = Self::with_capacity(lower);
        for item in iter {
            col.push(item);
        }
        col
    }
}

impl From<Vec<Option<i64>>> for Int64Column {
    fn from(v: Vec<Option<i64>>) -> Self {
        v.into_iter().collect()
    }
}

/// Compact 8-byte/row `f64` column paired with a lazy `NullBitmap`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Float64Column {
    values: Vec<f64>,
    nulls: NullBitmap,
}

impl Float64Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            values: Vec::with_capacity(cap),
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(values: Vec<f64>, nulls: NullBitmap) -> Self {
        Self { values, nulls }
    }

    #[inline]
    pub fn push(&mut self, v: Option<f64>) {
        match v {
            Some(f) => {
                self.values.push(f);
                self.nulls.push(true);
            }
            None => {
                self.values.push(0.0);
                self.nulls.push(false);
            }
        }
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<f64> {
        if self.nulls.is_null(row) {
            None
        } else {
            self.values.get(row).copied()
        }
    }

    #[inline]
    pub fn is_null(&self, row: usize) -> bool {
        self.nulls.is_null(row)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    #[inline]
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    pub fn shrink_to_fit(&mut self) {
        self.values.shrink_to_fit();
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.values.capacity() * mem::size_of::<f64>() + self.nulls.heap_bytes()
    }
}

impl FromIterator<Option<f64>> for Float64Column {
    fn from_iter<T: IntoIterator<Item = Option<f64>>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut col = Self::with_capacity(lower);
        for item in iter {
            col.push(item);
        }
        col
    }
}

impl From<Vec<Option<f64>>> for Float64Column {
    fn from(v: Vec<Option<f64>>) -> Self {
        v.into_iter().collect()
    }
}

/// Flat UTF-8 string arena avoiding per-cell `String` heap allocations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextColumn {
    offsets: Vec<u32>,
    data: String,
    nulls: NullBitmap,
}

impl Default for TextColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl TextColumn {
    pub fn new() -> Self {
        Self {
            offsets: vec![0],
            data: String::new(),
            nulls: NullBitmap::new(),
        }
    }

    pub fn with_capacity(rows: usize, avg_bytes_per_row: usize) -> Self {
        let mut offsets = Vec::with_capacity(rows.saturating_add(1));
        offsets.push(0);
        Self {
            offsets,
            data: String::with_capacity(rows.saturating_mul(avg_bytes_per_row)),
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(offsets: Vec<u32>, data: String, nulls: NullBitmap) -> Self {
        Self {
            offsets,
            data,
            nulls,
        }
    }

    #[inline]
    pub fn offsets(&self) -> &[u32] {
        &self.offsets
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        self.data.as_bytes()
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    #[inline]
    pub fn push(&mut self, v: Option<String>) {
        self.push_str(v.as_deref());
    }

    pub fn push_str(&mut self, v: Option<&str>) {
        match v {
            Some(s) => {
                let remaining = (u32::MAX as usize).saturating_sub(self.data.len());
                if s.len() <= remaining {
                    self.data.push_str(s);
                } else if remaining > 0 {
                    let mut end = remaining;
                    while end > 0 && !s.is_char_boundary(end) {
                        end -= 1;
                    }
                    if let Some(slice) = s.get(..end) {
                        self.data.push_str(slice);
                    }
                }
                let end_off = u32::try_from(self.data.len()).unwrap_or(u32::MAX);
                self.offsets.push(end_off);
                self.nulls.push(true);
            }
            None => {
                let end_off = self.offsets.last().copied().unwrap_or(0);
                self.offsets.push(end_off);
                self.nulls.push(false);
            }
        }
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<&str> {
        if self.nulls.is_null(row) {
            return None;
        }
        let start = *self.offsets.get(row)? as usize;
        let end = *self.offsets.get(row + 1)? as usize;
        if start <= end && end <= self.data.len() {
            self.data.get(start..end)
        } else {
            None
        }
    }

    #[inline]
    pub fn is_null(&self, row: usize) -> bool {
        self.nulls.is_null(row)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.nulls.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.nulls.is_empty()
    }

    pub fn shrink_to_fit(&mut self) {
        self.offsets.shrink_to_fit();
        self.data.shrink_to_fit();
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.offsets.capacity() * mem::size_of::<u32>()
            + self.data.capacity()
            + self.nulls.heap_bytes()
    }
}

impl FromIterator<Option<String>> for TextColumn {
    fn from_iter<T: IntoIterator<Item = Option<String>>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut col = Self::with_capacity(lower, 16);
        for item in iter {
            col.push_str(item.as_deref());
        }
        col
    }
}

impl From<Vec<Option<String>>> for TextColumn {
    fn from(v: Vec<Option<String>>) -> Self {
        v.into_iter().collect()
    }
}

/// Flat binary arena avoiding per-cell `Vec<u8>` heap allocations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytesColumn {
    offsets: Vec<u32>,
    data: Vec<u8>,
    nulls: NullBitmap,
}

impl Default for BytesColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl BytesColumn {
    pub fn new() -> Self {
        Self {
            offsets: vec![0],
            data: Vec::new(),
            nulls: NullBitmap::new(),
        }
    }

    pub fn with_capacity(rows: usize, avg_bytes_per_row: usize) -> Self {
        let mut offsets = Vec::with_capacity(rows.saturating_add(1));
        offsets.push(0);
        Self {
            offsets,
            data: Vec::with_capacity(rows.saturating_mul(avg_bytes_per_row)),
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(offsets: Vec<u32>, data: Vec<u8>, nulls: NullBitmap) -> Self {
        Self {
            offsets,
            data,
            nulls,
        }
    }

    #[inline]
    pub fn offsets(&self) -> &[u32] {
        &self.offsets
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    #[inline]
    pub fn push(&mut self, v: Option<Vec<u8>>) {
        self.push_bytes(v.as_deref());
    }

    pub fn push_bytes(&mut self, v: Option<&[u8]>) {
        match v {
            Some(bytes) => {
                let remaining = (u32::MAX as usize).saturating_sub(self.data.len());
                let take = bytes.len().min(remaining);
                if let Some(slice) = bytes.get(..take) {
                    self.data.extend_from_slice(slice);
                }
                let end_off = u32::try_from(self.data.len()).unwrap_or(u32::MAX);
                self.offsets.push(end_off);
                self.nulls.push(true);
            }
            None => {
                let end_off = self.offsets.last().copied().unwrap_or(0);
                self.offsets.push(end_off);
                self.nulls.push(false);
            }
        }
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<&[u8]> {
        if self.nulls.is_null(row) {
            return None;
        }
        let start = *self.offsets.get(row)? as usize;
        let end = *self.offsets.get(row + 1)? as usize;
        self.data.get(start..end)
    }

    #[inline]
    pub fn is_null(&self, row: usize) -> bool {
        self.nulls.is_null(row)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.nulls.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.nulls.is_empty()
    }

    pub fn shrink_to_fit(&mut self) {
        self.offsets.shrink_to_fit();
        self.data.shrink_to_fit();
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.offsets.capacity() * mem::size_of::<u32>()
            + self.data.capacity()
            + self.nulls.heap_bytes()
    }
}

impl FromIterator<Option<Vec<u8>>> for BytesColumn {
    fn from_iter<T: IntoIterator<Item = Option<Vec<u8>>>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut col = Self::with_capacity(lower, 16);
        for item in iter {
            col.push_bytes(item.as_deref());
        }
        col
    }
}

impl From<Vec<Option<Vec<u8>>>> for BytesColumn {
    fn from(v: Vec<Option<Vec<u8>>>) -> Self {
        v.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_null_bitmap_skips_allocation_when_non_null_and_handles_word_boundaries() {
        let mut non_null = Int64Column::with_capacity(130);
        for i in 0..130 {
            non_null.push(Some(i));
        }
        assert!(!non_null.nulls().has_nulls());
        assert_eq!(non_null.nulls().heap_bytes(), 0);
        assert_eq!(non_null.get(0), Some(0));
        assert_eq!(non_null.get(129), Some(129));
        assert_eq!(non_null.get(130), None);

        let mut mixed = Int64Column::new();
        for i in 0..140 {
            if i == 63 || i == 64 || i == 135 {
                mixed.push(None);
            } else {
                mixed.push(Some(i));
            }
        }
        assert!(mixed.nulls().has_nulls());
        assert_eq!(mixed.get(62), Some(62));
        assert_eq!(mixed.get(63), None);
        assert_eq!(mixed.get(64), None);
        assert_eq!(mixed.get(65), Some(65));
        assert_eq!(mixed.get(135), None);
        assert_eq!(mixed.get(139), Some(139));
    }

    #[test]
    fn text_column_preserves_empty_vs_null_and_utf8() {
        let mut col = TextColumn::new();
        col.push_str(Some("Hóa đơn #1"));
        col.push_str(Some(""));
        col.push_str(None);
        col.push_str(Some("Tiếng Việt"));

        assert_eq!(col.len(), 4);
        assert_eq!(col.get(0), Some("Hóa đơn #1"));
        assert_eq!(col.get(1), Some(""));
        assert!(!col.is_null(1));
        assert_eq!(col.get(2), None);
        assert!(col.is_null(2));
        assert_eq!(col.get(3), Some("Tiếng Việt"));
        assert!(col.heap_bytes() > 0);
        col.shrink_to_fit();
        assert_eq!(col.get(3), Some("Tiếng Việt"));
    }

    #[test]
    fn bytes_column_preserves_empty_vs_null() {
        let mut col = BytesColumn::new();
        col.push_bytes(Some(&[1, 2, 3]));
        col.push_bytes(Some(&[]));
        col.push_bytes(None);

        assert_eq!(col.len(), 3);
        assert_eq!(col.get(0), Some(&[1u8, 2, 3][..]));
        assert_eq!(col.get(1), Some(&[][..]));
        assert!(!col.is_null(1));
        assert_eq!(col.get(2), None);
        assert!(col.is_null(2));
    }
}
