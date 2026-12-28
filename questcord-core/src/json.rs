
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
   Null,
   Bool(bool),
   Num(f64),
   Str(String),
   Arr(Vec<Json>),
   Obj(Vec<(String, Json)>),
}

impl Json {
   #[must_use]
   pub fn parse(text: &str) -> Option<Self> {
      let mut parser = Parser {
         bytes: text.as_bytes(),
         at: 0,
      };
      parser.skip_ws();
      let value = parser.value()?;
      parser.skip_ws();
      (parser.at == parser.bytes.len()).then_some(value)
   }

   #[must_use]
   pub fn get(&self, key: &str) -> Option<&Self> {
      let Self::Obj(entries) = self else {
         return None;
      };
      entries.iter().find(|(name, _)| name == key).map(|(_, value)| value)
   }

   #[must_use]
   pub fn items(&self) -> &[Self] {
      match self {
         Self::Arr(items) => items,
         _ => &[],
      }
   }

   #[must_use]
   pub fn entries(&self) -> &[(String, Self)] {
      match self {
         Self::Obj(entries) => entries,
         _ => &[],
      }
   }

   #[must_use]
   pub fn as_str(&self) -> Option<&str> {
      match self {
         Self::Str(text) => Some(text),
         _ => None,
      }
   }

   #[must_use]
   pub fn as_f64(&self) -> Option<f64> {
      match self {
         Self::Num(number) => Some(*number),
         Self::Str(text) => text.trim().parse::<f64>().ok(),
         _ => None,
      }
   }

   #[must_use]
   pub fn as_bool(&self) -> Option<bool> {
      match self {
         Self::Bool(value) => Some(*value),
         _ => None,
      }
   }

   #[must_use]
   pub fn at(&self, path: &[&str]) -> Option<&Self> {
      let (first, rest) = path.split_first()?;
      let next = self.get(first)?;
      if rest.is_empty() {
         Some(next)
      } else {
         next.at(rest)
      }
   }

   #[must_use]
   pub fn is_null(&self) -> bool {
      matches!(self, Self::Null)
   }

   #[must_use]
   pub fn to_text(&self) -> String {
      let mut out = String::new();
      self.write(&mut out);
      out
   }

   fn write(&self, out: &mut String) {
      match self {
         Self::Null => out.push_str("null"),
         Self::Bool(true) => out.push_str("true"),
         Self::Bool(false) => out.push_str("false"),
         Self::Num(number) => {
            if number.fract() == 0.0 && number.abs() < 9.0e15 {
               #[expect(
                  clippy::cast_possible_truncation,
                  reason = "whole numbers in range convert to i64"
               )]
               let whole = *number as i64;
               out.push_str(&whole.to_string());
            } else {
               out.push_str(&number.to_string());
            }
         },
         Self::Str(text) => write_str(out, text),
         Self::Arr(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
               if index > 0 {
                  out.push(',');
               }
               item.write(out);
            }
            out.push(']');
         },
         Self::Obj(entries) => {
            out.push('{');
            for (index, (key, value)) in entries.iter().enumerate() {
               if index > 0 {
                  out.push(',');
               }
               write_str(out, key);
               out.push(':');
               value.write(out);
            }
            out.push('}');
         },
      }
   }
}

fn write_str(out: &mut String, text: &str) {
   out.push('"');
   for ch in text.chars() {
      match ch {
         '"' => out.push_str("\\\""),
         '\\' => out.push_str("\\\\"),
         '\n' => out.push_str("\\n"),
         '\r' => out.push_str("\\r"),
         '\t' => out.push_str("\\t"),
         c if (c as u32) < 0x20 => {
            out.push_str(&format!("\\u{:04x}", c as u32));
         },
         c => out.push(c),
      }
   }
   out.push('"');
}

struct Parser<'a> {
   bytes: &'a [u8],
   at: usize,
}

impl Parser<'_> {
   fn skip_ws(&mut self) {
      while let Some(&byte) = self.bytes.get(self.at) {
         if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
         } else {
            break;
         }
      }
   }

   fn peek(&self) -> Option<u8> {
      self.bytes.get(self.at).copied()
   }

   fn bump(&mut self) -> Option<u8> {
      let byte = self.peek()?;
      self.at += 1;
      Some(byte)
   }

   fn starts(&self, text: &[u8]) -> bool {
      self.bytes.get(self.at..self.at + text.len()) == Some(text)
   }

   fn value(&mut self) -> Option<Json> {
      self.skip_ws();
      match self.peek()? {
         b'n' => {
            self.starts(b"null").then(|| {
               self.at += 4;
               Json::Null
            })
         },
         b't' => {
            self.starts(b"true").then(|| {
               self.at += 4;
               Json::Bool(true)
            })
         },
         b'f' => {
            self.starts(b"false").then(|| {
               self.at += 5;
               Json::Bool(false)
            })
         },
         b'"' => self.string().map(Json::Str),
         b'[' => self.array(),
         b'{' => self.object(),
         b'-' | b'0'..=b'9' => self.number(),
         _ => None,
      }
   }

   fn string(&mut self) -> Option<String> {
      if self.bump()? != b'"' {
         return None;
      }
      let mut out = String::new();
      loop {
         let byte = self.bump()?;
         match byte {
            b'"' => return Some(out),
            b'\\' => match self.bump()? {
               b'"' => out.push('"'),
               b'\\' => out.push('\\'),
               b'/' => out.push('/'),
               b'b' => out.push('\u{8}'),
               b'f' => out.push('\u{c}'),
               b'n' => out.push('\n'),
               b'r' => out.push('\r'),
               b't' => out.push('\t'),
               b'u' => {
                  let code = self.hex4()?;
                  if (0xD800..0xDC00).contains(&code) {
                     if self.bump()? != b'\\' || self.bump()? != b'u' {
                        return None;
                     }
                     let low = self.hex4()?;
                     if !(0xDC00..0xE000).contains(&low) {
                        return None;
                     }
                     let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                     out.push(char::from_u32(combined)?);
                  } else {
                     out.push(char::from_u32(code)?);
                  }
               },
               _ => return None,
            },
            byte if byte < 0x20 => return None,
            byte if byte < 0x80 => out.push(byte as char),
            first => {
               let width = match first {
                  0xC0..=0xDF => 1,
                  0xE0..=0xEF => 2,
                  0xF0..=0xF7 => 3,
                  _ => return None,
               };
               let start = self.at - 1;
               self.at += width;
               let slice = self.bytes.get(start..self.at)?;
               out.push_str(std::str::from_utf8(slice).ok()?);
            },
         }
      }
   }

   fn hex4(&mut self) -> Option<u32> {
      let mut value = 0u32;
      for _ in 0..4 {
         let byte = self.bump()?;
         let digit = match byte {
            b'0'..=b'9' => u32::from(byte - b'0'),
            b'a'..=b'f' => u32::from(byte - b'a') + 10,
            b'A'..=b'F' => u32::from(byte - b'A') + 10,
            _ => return None,
         };
         value = value * 16 + digit;
      }
      Some(value)
   }

   fn number(&mut self) -> Option<Json> {
      let start = self.at;
      if self.peek() == Some(b'-') {
         self.at += 1;
      }
      let digits_start = self.at;
      while let Some(b'0'..=b'9') = self.peek() {
         self.at += 1;
      }
      if self.at == digits_start {
         return None;
      }
      if self.peek() == Some(b'.') {
         self.at += 1;
         let frac_start = self.at;
         while let Some(b'0'..=b'9') = self.peek() {
            self.at += 1;
         }
         if self.at == frac_start {
            return None;
         }
      }
      if matches!(self.peek(), Some(b'e' | b'E')) {
         self.at += 1;
         if matches!(self.peek(), Some(b'+' | b'-')) {
            self.at += 1;
         }
         let exp_start = self.at;
         while let Some(b'0'..=b'9') = self.peek() {
            self.at += 1;
         }
         if self.at == exp_start {
            return None;
         }
      }
      let text = std::str::from_utf8(self.bytes.get(start..self.at)?).ok()?;
      text.parse::<f64>().ok().map(Json::Num)
   }

   fn array(&mut self) -> Option<Json> {
      self.at += 1;
      let mut items = Vec::new();
      self.skip_ws();
      if self.peek() == Some(b']') {
         self.at += 1;
         return Some(Json::Arr(items));
      }
      loop {
         items.push(self.value()?);
         self.skip_ws();
         match self.bump()? {
            b',' => {},
            b']' => return Some(Json::Arr(items)),
            _ => return None,
         }
      }
   }

   fn object(&mut self) -> Option<Json> {
      self.at += 1;
      let mut entries = Vec::new();
      self.skip_ws();
      if self.peek() == Some(b'}') {
         self.at += 1;
         return Some(Json::Obj(entries));
      }
      loop {
         self.skip_ws();
         let key = self.string()?;
         self.skip_ws();
         if self.bump()? != b':' {
            return None;
         }
         let value = self.value()?;
         entries.push((key, value));
         self.skip_ws();
         match self.bump()? {
            b',' => {},
            b'}' => return Some(Json::Obj(entries)),
            _ => return None,
         }
      }
   }
}
