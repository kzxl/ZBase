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

/// Bit-packed 1-bit/row `bool` column paired with a lazy `NullBitmap` (4-8x smaller than `Vec<Option<bool>>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoolColumn {
    bits: Vec<u64>,
    nulls: NullBitmap,
}

impl BoolColumn {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(rows: usize) -> Self {
        Self {
            bits: Vec::with_capacity(rows.div_ceil(64)),
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(bits: Vec<u64>, nulls: NullBitmap) -> Self {
        Self { bits, nulls }
    }

    #[inline]
    pub fn bits(&self) -> &[u64] {
        &self.bits
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    #[inline]
    pub fn push(&mut self, v: Option<bool>) {
        let idx = self.nulls.len();
        let word_idx = idx >> 6;
        if word_idx >= self.bits.len() {
            self.bits.push(0);
        }
        match v {
            Some(true) => {
                if let Some(w) = self.bits.get_mut(word_idx) {
                    *w |= 1u64 << (idx & 63);
                }
                self.nulls.push(true);
            }
            Some(false) => {
                self.nulls.push(true);
            }
            None => {
                self.nulls.push(false);
            }
        }
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<bool> {
        if self.nulls.is_null(row) {
            return None;
        }
        let word = *self.bits.get(row >> 6)?;
        Some((word & (1u64 << (row & 63))) != 0)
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
        self.bits.shrink_to_fit();
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.bits.capacity() * mem::size_of::<u64>() + self.nulls.heap_bytes()
    }
}

impl FromIterator<Option<bool>> for BoolColumn {
    fn from_iter<T: IntoIterator<Item = Option<bool>>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut col = Self::with_capacity(lower);
        for item in iter {
            col.push(item);
        }
        col
    }
}

impl From<Vec<Option<bool>>> for BoolColumn {
    fn from(v: Vec<Option<bool>>) -> Self {
        v.into_iter().collect()
    }
}

#[derive(Debug, Clone)]
enum TextStorage {
    Flat {
        offsets: Vec<u32>,
        data: String,
    },
    Dict {
        dict_offsets: Vec<u32>,
        dict_data: String,
        codes: Vec<u16>,
    },
}

/// Compact UTF-8 string column with transparent dictionary encoding for repetitive values.
#[derive(Debug, Clone)]
pub struct TextColumn {
    storage: TextStorage,
    nulls: NullBitmap,
}

impl PartialEq for TextColumn {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        (0..self.len()).all(|i| self.get(i) == other.get(i))
    }
}

impl Eq for TextColumn {}

impl Default for TextColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl TextColumn {
    pub fn new() -> Self {
        Self {
            storage: TextStorage::Flat {
                offsets: vec![0],
                data: String::new(),
            },
            nulls: NullBitmap::new(),
        }
    }

    pub fn with_capacity(rows: usize, avg_bytes_per_row: usize) -> Self {
        let mut offsets = Vec::with_capacity(rows.saturating_add(1));
        offsets.push(0);
        Self {
            storage: TextStorage::Flat {
                offsets,
                data: String::with_capacity(rows.saturating_mul(avg_bytes_per_row)),
            },
            nulls: NullBitmap::new(),
        }
    }

    pub fn from_raw(offsets: Vec<u32>, data: String, nulls: NullBitmap) -> Self {
        Self {
            storage: TextStorage::Flat { offsets, data },
            nulls,
        }
    }

    pub fn from_dict_raw(
        dict_offsets: Vec<u32>,
        dict_data: String,
        codes: Vec<u16>,
        nulls: NullBitmap,
    ) -> Self {
        Self {
            storage: TextStorage::Dict {
                dict_offsets,
                dict_data,
                codes,
            },
            nulls,
        }
    }

    #[inline]
    pub fn is_dict(&self) -> bool {
        matches!(self.storage, TextStorage::Dict { .. })
    }

    #[inline]
    pub fn flat_parts(&self) -> Option<(&[u32], &[u8])> {
        match &self.storage {
            TextStorage::Flat { offsets, data } => Some((offsets, data.as_bytes())),
            TextStorage::Dict { .. } => None,
        }
    }

    #[inline]
    pub fn dict_parts(&self) -> Option<(&[u32], &[u8], &[u16])> {
        match &self.storage {
            TextStorage::Dict {
                dict_offsets,
                dict_data,
                codes,
            } => Some((dict_offsets, dict_data.as_bytes(), codes)),
            TextStorage::Flat { .. } => None,
        }
    }

    #[inline]
    pub fn nulls(&self) -> &NullBitmap {
        &self.nulls
    }

    fn ensure_flat_mut(&mut self) -> (&mut Vec<u32>, &mut String) {
        if let TextStorage::Dict {
            dict_offsets,
            dict_data,
            codes,
        } = &self.storage
        {
            let rows = self.nulls.len();
            let mut offsets = Vec::with_capacity(rows.saturating_add(1));
            offsets.push(0);
            let mut flat = String::with_capacity(rows.saturating_mul(16));
            for (r, &code) in codes.iter().enumerate() {
                if !self.nulls.is_null(r) {
                    let c = code as usize;
                    if let (Some(&s), Some(&e)) = (dict_offsets.get(c), dict_offsets.get(c + 1)) {
                        if let Some(val) = dict_data.get(s as usize..e as usize) {
                            flat.push_str(val);
                        }
                    }
                }
                offsets.push(u32::try_from(flat.len()).unwrap_or(u32::MAX));
            }
            self.storage = TextStorage::Flat { offsets, data: flat };
        }
        match &mut self.storage {
            TextStorage::Flat { offsets, data } => (offsets, data),
            TextStorage::Dict { .. } => unreachable!(),
        }
    }

    #[inline]
    pub fn push(&mut self, v: Option<String>) {
        self.push_str(v.as_deref());
    }

    pub fn push_str(&mut self, v: Option<&str>) {
        let _ = &self.nulls;
        let has_val = v.is_some();
        {
            let (offsets, data) = self.ensure_flat_mut();
            match v {
                Some(s) => {
                    let remaining = (u32::MAX as usize).saturating_sub(data.len());
                    if s.len() <= remaining {
                        data.push_str(s);
                    } else if remaining > 0 {
                        let mut end = remaining;
                        while end > 0 && !s.is_char_boundary(end) {
                            end -= 1;
                        }
                        if let Some(slice) = s.get(..end) {
                            data.push_str(slice);
                        }
                    }
                    let end_off = u32::try_from(data.len()).unwrap_or(u32::MAX);
                    offsets.push(end_off);
                }
                None => {
                    let end_off = offsets.last().copied().unwrap_or(0);
                    offsets.push(end_off);
                }
            }
        }
        self.nulls.push(has_val);
    }

    #[inline]
    pub fn get(&self, row: usize) -> Option<&str> {
        if self.nulls.is_null(row) {
            return None;
        }
        match &self.storage {
            TextStorage::Flat { offsets, data } => {
                let start = *offsets.get(row)? as usize;
                let end = *offsets.get(row + 1)? as usize;
                if start <= end && end <= data.len() {
                    data.get(start..end)
                } else {
                    None
                }
            }
            TextStorage::Dict {
                dict_offsets,
                dict_data,
                codes,
            } => {
                let code = *codes.get(row)? as usize;
                let start = *dict_offsets.get(code)? as usize;
                let end = *dict_offsets.get(code + 1)? as usize;
                if start <= end && end <= dict_data.len() {
                    dict_data.get(start..end)
                } else {
                    None
                }
            }
        }
    }

    #[inline]
    pub fn dict_code(&self, row: usize) -> Option<u16> {
        if self.nulls.is_null(row) {
            return None;
        }
        match &self.storage {
            TextStorage::Dict { codes, .. } => codes.get(row).copied(),
            TextStorage::Flat { .. } => None,
        }
    }

    /// Evaluates ASCII case-insensitive substring matching once per unique dictionary entry.
    pub fn matching_dict_codes<F>(&self, mut pred: F) -> Option<Vec<bool>>
    where
        F: FnMut(&str) -> bool,
    {
        let TextStorage::Dict {
            dict_offsets,
            dict_data,
            ..
        } = &self.storage
        else {
            return None;
        };
        let entry_count = dict_offsets.len().saturating_sub(1);
        let mut flags = Vec::with_capacity(entry_count);
        for c in 0..entry_count {
            let s = dict_offsets[c] as usize;
            let e = dict_offsets[c + 1] as usize;
            let hit = dict_data.get(s..e).is_some_and(&mut pred);
            flags.push(hit);
        }
        Some(flags)
    }

    /// Converts flat storage into compact `u16` dictionary encoding when cardinality is low.
    pub fn try_compress_dictionary(&mut self) -> bool {
        const MIN_ROWS: usize = 256;
        const MAX_UNIQUE: usize = 4_096;

        let TextStorage::Flat { offsets, data } = &self.storage else {
            return false;
        };
        let rows = self.nulls.len();
        if rows < MIN_ROWS || offsets.len() <= rows {
            return false;
        }
        let flat_bytes = offsets.len() * mem::size_of::<u32>() + data.len();
        let mut map: std::collections::HashMap<&str, u16> =
            std::collections::HashMap::with_capacity(64);
        let mut dict_offsets = Vec::with_capacity(65);
        dict_offsets.push(0u32);
        let mut dict_data = String::new();
        let mut codes = Vec::with_capacity(rows);

        for r in 0..rows {
            if self.nulls.is_null(r) {
                codes.push(0);
                continue;
            }
            let s = offsets[r] as usize;
            let e = offsets[r + 1] as usize;
            let val = match data.get(s..e) {
                Some(v) => v,
                None => {
                    codes.push(0);
                    continue;
                }
            };
            if let Some(&code) = map.get(val) {
                codes.push(code);
            } else {
                if map.len() >= MAX_UNIQUE {
                    return false;
                }
                let Ok(code) = u16::try_from(map.len()) else {
                    return false;
                };
                map.insert(val, code);
                dict_data.push_str(val);
                dict_offsets.push(u32::try_from(dict_data.len()).unwrap_or(u32::MAX));
                codes.push(code);
            }
        }

        let dict_bytes =
            dict_offsets.len() * mem::size_of::<u32>() + dict_data.len() + codes.len() * 2;
        if dict_bytes >= (flat_bytes * 70) / 100 {
            return false;
        }
        drop(map);
        dict_offsets.shrink_to_fit();
        dict_data.shrink_to_fit();
        codes.shrink_to_fit();
        self.storage = TextStorage::Dict {
            dict_offsets,
            dict_data,
            codes,
        };
        true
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
        let _ = self.try_compress_dictionary();
        match &mut self.storage {
            TextStorage::Flat { offsets, data } => {
                offsets.shrink_to_fit();
                data.shrink_to_fit();
            }
            TextStorage::Dict {
                dict_offsets,
                dict_data,
                codes,
            } => {
                dict_offsets.shrink_to_fit();
                dict_data.shrink_to_fit();
                codes.shrink_to_fit();
            }
        }
        self.nulls.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        let storage_bytes = match &self.storage {
            TextStorage::Flat { offsets, data } => {
                offsets.capacity() * mem::size_of::<u32>() + data.capacity()
            }
            TextStorage::Dict {
                dict_offsets,
                dict_data,
                codes,
            } => {
                dict_offsets.capacity() * mem::size_of::<u32>()
                    + dict_data.capacity()
                    + codes.capacity() * mem::size_of::<u16>()
            }
        };
        storage_bytes + self.nulls.heap_bytes()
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

    #[test]
    fn bool_column_bit_packing_roundtrip_and_ram_savings() {
        let mut col = BoolColumn::with_capacity(10_000);
        let mut legacy = Vec::with_capacity(10_000);
        for i in 0..10_000 {
            let v = if i % 97 == 0 {
                None
            } else {
                Some(i % 3 == 0)
            };
            col.push(v);
            legacy.push(v);
        }
        col.shrink_to_fit();
        assert_eq!(col.len(), 10_000);
        for (i, expected) in legacy.iter().enumerate() {
            assert_eq!(col.get(i), *expected);
        }
        let legacy_bytes = legacy.capacity() * mem::size_of::<Option<bool>>();
        assert!(
            col.heap_bytes() < legacy_bytes / 2,
            "bit-packed BoolColumn ({}) should be <50% of Option<bool> ({})",
            col.heap_bytes(),
            legacy_bytes
        );
    }

    #[test]
    fn text_column_dict_compression_saves_ram_and_preserves_values() {
        let regions = ["HN-01-NORTH", "HCM-02-SOUTH", "DN-03-CENTRAL", "CT-04-MEKONG"];
        let mut col = TextColumn::with_capacity(10_000, 16);
        let mut raw_flat = TextColumn::with_capacity(10_000, 16);
        for i in 0..10_000 {
            let v = if i % 250 == 0 {
                None
            } else {
                Some(regions[i & 3])
            };
            col.push_str(v);
            raw_flat.push_str(v);
        }
        let before_bytes = col.heap_bytes();
        col.shrink_to_fit();
        assert!(col.is_dict(), "repetitive ERP text column must switch to Dict");
        assert_eq!(col, raw_flat);
        assert!(
            col.heap_bytes() * 3 < before_bytes,
            "dict heap_bytes ({}) should be <33% of flat ({})",
            col.heap_bytes(),
            before_bytes
        );
        let flags = col
            .matching_dict_codes(|s| s.contains("SOUTH"))
            .expect("dict flags");
        let hits: usize = (0..col.len())
            .filter(|&r| col.dict_code(r).is_some_and(|c| flags[c as usize]))
            .count();
        assert!(hits > 2_400);
    }
}
