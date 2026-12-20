use std::io::{self, Write};

pub fn prompt(output: &mut impl Write) -> io::Result<()> {
    write!(output, "\n--- You ---\nyou> ")?;
    output.flush()
}

pub fn answer(output: &mut impl Write, text: &str) -> io::Result<()> {
    writeln!(output, "\n--- Myharness ---")?;
    for line in visible(text).split('\n') {
        writeln!(output, "agent> {line}")?;
    }
    Ok(())
}

pub fn tool_start(output: &mut impl Write, name: &str) -> io::Result<()> {
    writeln!(
        output,
        "\n--- Tool: {} ---",
        visible(name).replace('\n', "\\n")
    )
}

pub fn tool_result(
    output: &mut impl Write,
    name: &str,
    result: &serde_json::Value,
) -> io::Result<()> {
    let text = if result["ok"] == true {
        format!("{name} completed.")
    } else {
        format!(
            "{name} failed: {}",
            result["error"].as_str().unwrap_or("unknown error")
        )
    };
    for line in visible(&text).split('\n') {
        writeln!(output, "tool> {line}")?;
    }
    Ok(())
}

pub fn system(output: &mut impl Write, text: &str) -> io::Result<()> {
    for line in visible(text).split('\n') {
        writeln!(output, "system> {line}")?;
    }
    output.flush()
}

pub fn visible(text: &str) -> String {
    let mut result = String::new();
    for character in text.replace("\r\n", "\n").chars() {
        if (character.is_control() && character != '\n' && character != '\t')
            || matches!(character, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            result.extend(character.escape_default());
        } else {
            result.push(character);
        }
    }
    result
}
