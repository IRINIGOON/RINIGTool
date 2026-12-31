use std::collections::HashMap;

const KEY_STR_BASE64: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_index(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        b'=' => Some(0),
        _ => None,
    }
}

/// Exact JS-compatible LZString.compressToBase64 (operates on UTF-16 code units).
pub fn compress_to_base64(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut res = compress_utf16(input, 6, |a| KEY_STR_BASE64[a as usize] as char);
    match res.len() % 4 {
        0 => res,
        1 => {
            res.push_str("===");
            res
        }
        2 => {
            res.push_str("==");
            res
        }
        3 => {
            res.push('=');
            res
        }
        _ => res,
    }
}

/// Exact JS-compatible LZString.decompressFromBase64 (returns UTF-8 String from UTF-16 units).
pub fn decompress_from_base64(input: &str) -> Result<String, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Ok(String::new());
    }
    let len = clean.len();
    decompress_utf16(len, 32, |idx| {
        clean
            .get(idx)
            .and_then(|&b| base64_index(b))
            .unwrap_or(0)
    })
}

fn compress_utf16<F>(uncompressed: &str, bits_per_char: u32, get_char_from_int: F) -> String
where
    F: Fn(u32) -> char,
{
    let units: Vec<u16> = uncompressed.encode_utf16().collect();
    if units.is_empty() {
        return String::new();
    }

    let mut context_dictionary: HashMap<Vec<u16>, u32> = HashMap::new();
    let mut context_dictionary_to_create: HashMap<Vec<u16>, bool> = HashMap::new();
    let mut context_w: Vec<u16> = Vec::new();
    let mut context_enlarge_in: i32 = 2;
    let mut context_dict_size: u32 = 3;
    let mut context_num_bits: u32 = 2;
    let mut context_data: Vec<char> = Vec::new();
    let mut context_data_val: u32 = 0;
    let mut context_data_position: u32 = 0;

    let mut write_bits = |mut value: u32, count: u32| {
        for _ in 0..count {
            context_data_val = (context_data_val << 1) | (value & 1);
            if context_data_position == bits_per_char - 1 {
                context_data_position = 0;
                context_data.push(get_char_from_int(context_data_val));
                context_data_val = 0;
            } else {
                context_data_position += 1;
            }
            value >>= 1;
        }
    };

    for &unit in &units {
        let context_c = vec![unit];
        if !context_dictionary.contains_key(&context_c) {
            context_dictionary.insert(context_c.clone(), context_dict_size);
            context_dict_size += 1;
            context_dictionary_to_create.insert(context_c.clone(), true);
        }

        let mut context_wc = context_w.clone();
        context_wc.push(unit);

        if context_dictionary.contains_key(&context_wc) {
            context_w = context_wc;
        } else {
            if context_dictionary_to_create.contains_key(&context_w) {
                let first = context_w[0] as u32;
                if first < 256 {
                    write_bits(0, context_num_bits);
                    write_bits(first, 8);
                } else {
                    write_bits(1, context_num_bits);
                    write_bits(first, 16);
                }
                context_enlarge_in -= 1;
                if context_enlarge_in == 0 {
                    context_enlarge_in = 1 << context_num_bits;
                    context_num_bits += 1;
                }
                context_dictionary_to_create.remove(&context_w);
            } else {
                let code = *context_dictionary.get(&context_w).unwrap();
                write_bits(code, context_num_bits);
            }

            context_enlarge_in -= 1;
            if context_enlarge_in == 0 {
                context_enlarge_in = 1 << context_num_bits;
                context_num_bits += 1;
            }

            context_dictionary.insert(context_wc, context_dict_size);
            context_dict_size += 1;
            context_w = context_c;
        }
    }

    if !context_w.is_empty() {
        if context_dictionary_to_create.contains_key(&context_w) {
            let first = context_w[0] as u32;
            if first < 256 {
                write_bits(0, context_num_bits);
                write_bits(first, 8);
            } else {
                write_bits(1, context_num_bits);
                write_bits(first, 16);
            }
            context_enlarge_in -= 1;
            if context_enlarge_in == 0 {
                context_enlarge_in = 1 << context_num_bits;
                context_num_bits += 1;
            }
            context_dictionary_to_create.remove(&context_w);
        } else {
            let code = *context_dictionary.get(&context_w).unwrap();
            write_bits(code, context_num_bits);
        }
        context_enlarge_in -= 1;
        if context_enlarge_in == 0 {
            context_num_bits += 1;
        }
    }

    // End of stream marker (2)
    write_bits(2, context_num_bits);

    // Flush remaining bits
    loop {
        context_data_val <<= 1;
        if context_data_position == bits_per_char - 1 {
            context_data.push(get_char_from_int(context_data_val));
            break;
        } else {
            context_data_position += 1;
        }
    }

    context_data.into_iter().collect()
}

struct BitReader<F> {
    data_val: u32,
    data_position: u32,
    reset_value: u32,
    data_index: usize,
    get_next_value: F,
}

impl<F: Fn(usize) -> u32> BitReader<F> {
    fn new(reset_value: u32, get_next_value: F) -> Self {
        let data_val = get_next_value(0);
        Self {
            data_val,
            data_position: reset_value,
            reset_value,
            data_index: 1,
            get_next_value,
        }
    }

    fn read_bits(&mut self, max_power_bits: u32) -> u32 {
        let mut bits: u32 = 0;
        let maxpower: u32 = 1 << max_power_bits;
        let mut power: u32 = 1;
        while power != maxpower {
            let resb = self.data_val & self.data_position;
            self.data_position >>= 1;
            if self.data_position == 0 {
                self.data_position = self.reset_value;
                self.data_val = (self.get_next_value)(self.data_index);
                self.data_index += 1;
            }
            if resb > 0 {
                bits |= power;
            }
            power <<= 1;
        }
        bits
    }
}

fn decompress_utf16<F>(length: usize, reset_value: u32, get_next_value: F) -> Result<String, String>
where
    F: Fn(usize) -> u32,
{
    let mut dictionary: Vec<Vec<u16>> = vec![vec![0], vec![1], vec![2]];
    let mut enlarge_in: i32 = 4;
    let mut dict_size: usize = 4;
    let mut num_bits: u32 = 3;
    let mut result: Vec<u16> = Vec::new();
    let mut reader = BitReader::new(reset_value, get_next_value);

    let next = reader.read_bits(2);
    let c: Vec<u16> = match next {
        0 => vec![reader.read_bits(8) as u16],
        1 => vec![reader.read_bits(16) as u16],
        2 => return Ok(String::new()),
        _ => return Err("Header LZString tidak valid".to_string()),
    };

    dictionary.push(c.clone()); // index 3
    let mut w = c.clone();
    result.extend_from_slice(&c);

    loop {
        if reader.data_index > length {
            return Err("Data LZString terpotong / korup".to_string());
        }

        let mut c_code = reader.read_bits(num_bits) as usize;
        match c_code {
            0 => {
                let ch = reader.read_bits(8) as u16;
                dictionary.push(vec![ch]);
                c_code = dict_size;
                dict_size += 1;
                enlarge_in -= 1;
            }
            1 => {
                let ch = reader.read_bits(16) as u16;
                dictionary.push(vec![ch]);
                c_code = dict_size;
                dict_size += 1;
                enlarge_in -= 1;
            }
            2 => {
                return String::from_utf16(&result)
                    .map_err(|e| format!("Hasil dekompresi UTF-16 tidak valid: {e}"));
            }
            _ => {}
        }

        if enlarge_in == 0 {
            enlarge_in = 1 << num_bits;
            num_bits += 1;
        }

        let entry = if c_code < dictionary.len() {
            dictionary[c_code].clone()
        } else if c_code == dict_size {
            let mut next_w = w.clone();
            next_w.push(w[0]);
            next_w
        } else {
            return Err(format!("Kode kamus LZString tidak valid: {c_code}"));
        };

        result.extend_from_slice(&entry);

        let mut new_dict_entry = w.clone();
        new_dict_entry.push(entry[0]);
        dictionary.push(new_dict_entry);
        dict_size += 1;
        enlarge_in -= 1;

        w = entry;

        if enlarge_in == 0 {
            enlarge_in = 1 << num_bits;
            num_bits += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_ascii_json_and_unicode() {
        let samples = [
            r#"{"party":{"_gold":99999,"_items":{"1":10,"2":5}},"actors":{"_data":[null,{"_name":"Hero","_hp":500}]}}"#,
            r#"{"title":"ドラゴンブラッド — Save 1","notes":"Tes Bahasa Indonesia & 日本語 🎮"}"#,
            "hello world",
        ];
        for sample in samples {
            let compressed = compress_to_base64(sample);
            let restored = decompress_from_base64(&compressed).expect("decompress ok");
            assert_eq!(restored, sample);
        }
    }
}
