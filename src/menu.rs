//! Parser for the menu file.
//!
//! ```text
//! # comment
//! background 0.1 0.13 0.32       root background colour (0..1 or 0..255)
//! color 0.8 0.2 0.2              colour for the following buttons at this level
//! "Label\nSecond line"  action   a button; the action is the rest of the line
//! "Submenu" {                    a button with sub-buttons; the brace may also
//!   "Child"  msg Hello           sit alone on the next line
//! }
//! ```

pub struct Node {
    pub label: String,
    pub action: String,
    pub color: [f32; 3],
    pub parent: usize,
    pub children: Vec<usize>,
}

pub struct Menu {
    pub nodes: Vec<Node>,
}

pub const MAX_NODES: usize = 256;

pub const PALETTE: [[f32; 3]; 8] = [
    [0.78, 0.20, 0.22], // red
    [0.90, 0.56, 0.16], // orange
    [0.88, 0.80, 0.26], // yellow
    [0.24, 0.62, 0.34], // green
    [0.18, 0.56, 0.74], // blue
    [0.38, 0.36, 0.80], // indigo
    [0.62, 0.32, 0.70], // violet
    [0.70, 0.71, 0.74], // grey
];

pub const DEFAULT_BG: [f32; 3] = [0.10, 0.13, 0.32];

struct Level {
    parent: usize,
    color: Option<[f32; 3]>,
    count: usize,
}

type Err = (usize, String);

fn parse_rgb(words: &mut std::str::SplitWhitespace, ln: usize) -> Result<[f32; 3], Err> {
    let mut c = [0.0f32; 3];
    for v in c.iter_mut() {
        let w = words
            .next()
            .ok_or((ln, "a colour needs three numbers: r g b".to_string()))?;
        *v = w
            .parse::<f32>()
            .map_err(|_| (ln, format!("\"{w}\" is not a number")))?;
    }
    if c.iter().any(|&v| v > 1.0) {
        for v in c.iter_mut() {
            *v /= 255.0;
        }
    }
    for v in c.iter_mut() {
        *v = v.clamp(0.0, 1.0);
    }
    Ok(c)
}

/// Read a quoted label from the start of `s`; returns the label and the rest.
fn parse_label(s: &str, ln: usize) -> Result<(String, &str), Err> {
    let mut label = String::new();
    let mut chars = s.char_indices().skip(1); // skip the opening quote
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => return Ok((label, &s[i + 1..])),
            '\\' => match chars.next() {
                Some((_, 'n')) => label.push('\n'),
                Some((_, c)) => label.push(c),
                None => break,
            },
            c => label.push(c),
        }
    }
    Err((ln, "the label has no closing quote".to_string()))
}

pub fn parse(src: &str) -> Result<Menu, Err> {
    let mut nodes = vec![Node {
        label: "buttonfly".to_string(),
        action: String::new(),
        color: DEFAULT_BG,
        parent: 0,
        children: Vec::new(),
    }];
    let mut stack = vec![Level { parent: 0, color: None, count: 0 }];
    let mut last: Option<usize> = None; // last button at this level, for "{"
    let mut open_line = Vec::new();

    for (i, raw) in src.lines().enumerate() {
        let ln = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut open_after = false;
        if line == "{" {
            open_after = true;
        } else if line == "}" {
            if stack.len() == 1 {
                return Err((ln, "this } has no matching {".to_string()));
            }
            let lvl = stack.pop().unwrap();
            open_line.pop();
            if lvl.count == 0 {
                return Err((ln, "a submenu needs at least one button".to_string()));
            }
            last = None;
            continue;
        } else if line.starts_with('"') {
            let (label, rest) = parse_label(line, ln)?;
            let mut action = rest.trim();
            if let Some(a) = action.strip_suffix('{') {
                action = a.trim_end();
                open_after = true;
            }
            if nodes.len() >= MAX_NODES {
                return Err((ln, format!("too many buttons (the limit is {})", MAX_NODES - 1)));
            }
            let depth = stack.len() - 1;
            let lvl = stack.last_mut().unwrap();
            let parent_color = nodes[lvl.parent].color;
            let color = lvl.color.unwrap_or_else(|| {
                let mut k = (lvl.count + depth * 3) % PALETTE.len();
                if PALETTE[k] == parent_color {
                    k = (k + 1) % PALETTE.len();
                }
                PALETTE[k]
            });
            lvl.count += 1;
            let id = nodes.len();
            let parent = lvl.parent;
            nodes.push(Node { label, action: action.to_string(), color, parent, children: Vec::new() });
            nodes[parent].children.push(id);
            last = Some(id);
        } else {
            let mut words = line.split_whitespace();
            match words.next().unwrap_or("") {
                "color" | ".color" | "colour" => {
                    let c = parse_rgb(&mut words, ln)?;
                    stack.last_mut().unwrap().color = Some(c);
                }
                "background" => {
                    nodes[0].color = parse_rgb(&mut words, ln)?;
                }
                w => {
                    return Err((
                        ln,
                        format!("expected a \"quoted label\", color, background, {{ or }}, found \"{w}\""),
                    ))
                }
            }
            continue;
        }
        if open_after {
            let Some(p) = last else {
                return Err((ln, "a { must follow the button it belongs to".to_string()));
            };
            stack.push(Level { parent: p, color: None, count: 0 });
            open_line.push(ln);
            last = None;
        }
    }
    if stack.len() > 1 {
        let ln = *open_line.last().unwrap();
        return Err((ln, "this { is never closed with }".to_string()));
    }
    if nodes[0].children.is_empty() {
        return Err((1, "the menu has no buttons".to_string()));
    }
    Ok(Menu { nodes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested() {
        let m = parse("\"A\" msg hi\n\"B\" {\n  \"C\"\n  \"D\\nE\" url x\n}\n\"F\"\n{\n\"G\"\n}\n").unwrap();
        assert_eq!(m.nodes[0].children, vec![1, 2, 5]);
        assert_eq!(m.nodes[2].children, vec![3, 4]);
        assert_eq!(m.nodes[4].label, "D\nE");
        assert_eq!(m.nodes[4].action, "url x");
        assert_eq!(m.nodes[1].action, "msg hi");
        assert_eq!(m.nodes[6].parent, 5);
    }

    #[test]
    fn errors() {
        assert_eq!(parse("\"A\" {\n\"B\"\n").err().unwrap().0, 1);
        assert_eq!(parse("\"A\"\n}\n").err().unwrap().0, 2);
        assert_eq!(parse("{\n").err().unwrap().0, 1);
        assert_eq!(parse("\"A\nB").err().unwrap().0, 1);
        assert!(parse("# nothing\n").is_err());
    }

    #[test]
    fn colours() {
        let m = parse("color 255 0 0\n\"A\"\n").unwrap();
        assert_eq!(m.nodes[1].color, [1.0, 0.0, 0.0]);
    }
}
