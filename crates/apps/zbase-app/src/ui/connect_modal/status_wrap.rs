pub(crate) fn wrap_status_lines(msg: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let cap = max_chars.max(8);
    let line_cap = max_lines.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut overflowed = false;

    'outer: for word in msg.split_whitespace() {
        let wlen = word.chars().count();
        let cur_len = current.chars().count();
        if cur_len == 0 && wlen <= cap {
            current.push_str(word);
            continue;
        }
        if cur_len > 0 && cur_len + 1 + wlen <= cap {
            current.push(' ');
            current.push_str(word);
            continue;
        }
        if cur_len > 0 {
            lines.push(std::mem::take(&mut current));
            if lines.len() >= line_cap {
                overflowed = true;
                break 'outer;
            }
        }
        if wlen <= cap {
            current.push_str(word);
        } else {
            let mut chunk = String::new();
            let mut chunk_len = 0usize;
            for ch in word.chars() {
                if chunk_len >= cap {
                    lines.push(std::mem::take(&mut chunk));
                    chunk_len = 0;
                    if lines.len() >= line_cap {
                        overflowed = true;
                        break 'outer;
                    }
                }
                chunk.push(ch);
                chunk_len += 1;
            }
            current = chunk;
        }
    }

    if !overflowed && !current.is_empty() {
        if lines.len() < line_cap {
            lines.push(current);
        } else {
            overflowed = true;
        }
    }
    if overflowed {
        if let Some(last) = lines.last_mut() {
            let keep = cap.saturating_sub(3);
            let truncated: String = last.chars().take(keep).collect();
            *last = format!("{truncated}...");
        }
    }
    lines
}
