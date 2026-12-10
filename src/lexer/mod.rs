use std::ffi::CString;

use strum::VariantArray;

use crate::lexer::{atom::Atom, tokens::{Assign, BinOpDiscs, Kwrd, Lit, OpMod, OpModKind, Tkn, UnOp}};

pub mod atom;
pub mod tokens;

const OPERATION_SYMS: &str = "+-*/%<>!=.,";
const VALID_IDENT_SYMBOLS: &str = "_`'";

pub fn lex<'file>(
    src: &str, 
    filename: &'file str
) -> Box<[Atom<'file, Tkn>]> {
    let mut tkns = Vec::new();

    let (mut col, mut row) = (1, 1);

    let mut in_single_comment = false;
    let mut multi_comment_level = 0;

    //TODO: use char indices so we can grab substring slices for atom tokens
    let chars = src.chars().collect::<Box<[_]>>();

    //TODO: iterate over graphemes instead
    let mut i = 0;
    while i < chars.len() {
        if let Some(_) = lex_strs(filename, &chars, &["\r\n", "\n"], &mut i, &mut col, row, ()) {
            col = 1;
            row += 1;
            in_single_comment = false;
        } else if !in_single_comment && let Some(_) = lex_str(filename, &chars, "//", &mut i, &mut col, row, ()) {
            in_single_comment = true;
        } else if !in_single_comment && let Some(_) = lex_str(filename, &chars, "/*", &mut i, &mut col, row, ()) {
            multi_comment_level += 1;
        } else if multi_comment_level > 0 && let Some(_) = lex_str(filename, &chars, "*/", &mut i, &mut col, row, ()) {
            multi_comment_level -= 1;
        } else if chars[i].is_whitespace() || in_single_comment || multi_comment_level > 0 {
            i += 1;
        } else if let Some(tkn) = (lex_delims(filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_assign_or_op(filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_float_lit   (filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_int_lit     (filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_string_lit  (filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_kwrds       (filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_ident       (filename, &chars, &mut i, &mut col, row))
            .or_else(||      lex_punct       (filename, &chars, &mut i, &mut col, row))
        {
            tkns.push(tkn);
        } else {
            tkns.push(Atom { value: Tkn::Invalid, col, row, filename });
            i += 1;
            col += 1;
        }
    }

    todo!();
}

fn lex_str<'file, T>(
    filename: &'file str, 
    chars: &[char], 
    str: &str,
    idx: &mut usize,
    col: &mut usize,
    row: usize,
    value: T,
) -> Option<Atom<'file, T>> {
    let src = &chars[*idx..];
    let comp = str.chars();
    if src.len() < str.len() {
        return None;
    }

    if src.iter().zip(comp.clone()).all(|(a, b)| *a == b) {
        let atom = Atom { filename, value, col: *col, row };
        let len = comp.count();
        *idx += len;
        *col += len;
        return Some(atom);
    }
    return None;
}

fn lex_strs<'file, T: Clone>(
    filename: &'file str,
    chars: &[char],
    strs: &[&str],
    idx: &mut usize,
    col: &mut usize,
    row: usize,
    value: T,
) -> Option<Atom<'file, T>> {
    return strs
        .iter()
        .filter_map(|str| lex_str(filename, chars, str, idx, col, row, value.clone()))
        .next();
}

fn lex_kwrds<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize,
) -> Option<Atom<'file, Tkn>> {
    Kwrd::VARIANTS
        .iter()
        .filter_map(|kwrd| lex_str(filename, chars, kwrd.get_key(), idx, col, row, Tkn::Kwrd(kwrd.clone())))
        .next()
}

fn lex_assign_or_op<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize
) -> Option<Atom<'file, Tkn>> {
    if let Some(bin_op) = BinOpDiscs::VARIANTS
        .iter()
        .filter_map(|op| lex_str(filename, chars, op.get_key(), idx, col, row, op.clone()))
        .next()
    {
        let can_assign = bin_op.value.can_be_assignable();

        let bin_op = if bin_op.value.can_have_modifiers() {
            //TODO: provide better error messaging in the case that modifiers are in the wrong order
            let op_mod = OpModKind::VARIANTS
                .iter()
                .filter_map(|kind| lex_str(
                    filename, 
                    chars, 
                    kind.get_key(), 
                    idx, 
                    col, 
                    row, 
                    kind.clone().to_mod()
                ))
                .fold(OpMod::NONE, |a, b| a | b.value);

            bin_op.map(|disc| disc.to_op_with_mod(op_mod.clone()))
        } else {
            bin_op.map(|disc| disc.to_op_without_mod())
        };

        if can_assign && let Some(_) = lex_str(filename, chars, "=", idx, col, row, ()) {
            return Some(bin_op.map(|op| Tkn::Assign(Assign { op: Some(op) })));
        }
        return Some(bin_op.map(Tkn::BinOp))
    }

    if let Some(un_op) = UnOp::VARIANTS
        .iter()
        .filter_map(|op| lex_str(filename, chars, op.get_key(), idx, col, row, op.clone()))
        .next() 
    {
        return Some(un_op.map(Tkn::UnOp));
    }

    return lex_str(filename, chars, "=", idx, col, row, Tkn::Assign(Assign { op: None }));
}

fn lex_delims<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize
) -> Option<Atom<'file, Tkn>> {
    lex_str(filename, chars, "(", idx, col, row, Tkn::OpenParen)
        .or_else(|| lex_str(filename, chars, ")", idx, col, row, Tkn::CloseParen))
        .or_else(|| lex_str(filename, chars, "[", idx, col, row, Tkn::OpenBracket))
        .or_else(|| lex_str(filename, chars, "]", idx, col, row, Tkn::CloseBracket))
        .or_else(|| lex_str(filename, chars, "{", idx, col, row, Tkn::OpenBrace))
        .or_else(|| lex_str(filename, chars, "}", idx, col, row, Tkn::CloseBrace))
}

fn lex_punct<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize
) -> Option<Atom<'file, Tkn>> {
    lex_str(filename, chars, "::", idx, col, row, Tkn::DoubleColon)
        .or_else(|| lex_str(filename, chars, ":", idx, col, row, Tkn::Colon))
        .or_else(|| lex_str(filename, chars, ";", idx, col, row, Tkn::Semicolon))
        .or_else(|| lex_str(filename, chars, ".", idx, col, row, Tkn::Dot))
        .or_else(|| lex_str(filename, chars, ",", idx, col, row, Tkn::Comma))
}

fn lex_float_lit<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize,
) -> Option<Atom<'file, Tkn>> {
    let mut i = *idx;
    let mut c = *col;

    let is_neg = lex_str(filename, chars, "-", &mut i, &mut c, row, ()).is_some();

    let mut before: &[_] = &[];
    let mut after: &[_] = &[];

    let before_start = i;
    //Before `.`
    while i < chars.len() {
        if chars[i].is_digit(10) {
            i += 1;
            c += 1;
            continue;
        } else if chars[i] == '.' {
            i += 1;
            c += 1;
            before = &chars[before_start..i];
            break;
        }
        return None;
    }

    let after_start = i;
    //After `.`
    while i < chars.len() {
        if chars[i].is_digit(10) {
            i += 1;
            continue;
        }
        i += 1;
        c += 1;
        after = &chars[after_start..i];
        break;
    }

    //TODO: check for type signatures (i.e. 6.9f32 or 4.20f64)
    //TODO: check for magnitude (i.e 6.9e3 or 4.20e-2)

    if before.is_empty() && after.is_empty() {
        return None;
    }

    let is_valid_after_char = chars[i].is_whitespace() || 
        chars[i] != '.' || 
        OPERATION_SYMS.contains(chars[i]);
    if after.is_empty() && !is_valid_after_char {
        return None;
    }

    let is_valid_after_char = chars[i].is_whitespace() || 
        OPERATION_SYMS.contains(chars[i]);
    if !after.is_empty() && !is_valid_after_char {
        return None;
    }

    let float = before.iter().chain(&['.']).chain(after).collect::<String>().parse::<f64>().ok()?;
    let float = float * if is_neg { -1. } else { 1. };

    *idx = i;
    *col = c;

    return Some(Atom {
        value: Tkn::Lit(Lit::Float(float)),
        row,
        col: *col,
        filename
    });
}

fn lex_int_lit<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize,
) -> Option<Atom<'file, Tkn>> {
    let mut i = *idx;
    let mut c = *col;

    let is_neg = lex_str(filename, chars, "-", &mut i, &mut c, row, ()).is_some();

    let radix = if let Some(_) = lex_str(filename, chars, "0b", &mut i, &mut c, row, ()) {
        2
    } else if let Some(_) = lex_str(filename, chars, "0o", &mut i, &mut c, row, ()) {
        8
    } else if let Some(_) = lex_str(filename, chars, "0x", &mut i, &mut c, row, ()) {
        16
    } else {
        10
    };

    let mut num = 0;
    while i < chars.len() {
        if chars[i] == '_' {
            i += 1;
            c += 1;
            continue;
        }

        if let Some(digit) = chars[i].to_digit(radix) {
            num *= radix as i32;
            num += digit as i32;
            i += 1;
            c += 1;
            continue;
        }
        
        i += 1;
        c += 1;
        break;
    }

    num *= if is_neg { -1 } else { 1 };

    //TODO: check for type signatures (i.e. 69s32 or 420sint)

    let is_valid_after_char = chars[i].is_whitespace() || 
        OPERATION_SYMS.contains(chars[i]);
    if !is_valid_after_char {
        return None;
    }

    *idx = i;
    *col = c;

    return Some(Atom {
        value: Tkn::Lit(Lit::Int(num as isize)),
        row,
        col: *col,
        filename
    });
}

fn lex_string_lit<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize
) -> Option<Atom<'file, Tkn>> {
    let mut i = *idx;
    let mut c = *col;

    let is_c_string = lex_str(filename, chars, Kwrd::StringC.get_key(), &mut i, &mut c, row, ()).is_some();

    if let Some(_) = lex_str(filename, chars, Kwrd::StringRaw.get_key(), &mut i, &mut c, row, ()) {
        let mut pounds = 0; 
        while i < chars.len() && chars[i] == '#' {
            pounds += 1;
            i += 1;
            c += 1;
        }
        lex_str(filename, chars, "\"", &mut i, &mut c, row, ())?;

        let start = i;
        while i < chars.len() {
            let end = i;
            if chars[i] != '"' {
                i += 1;
                c += 1;
                continue;
            }

            i += 1;
            c += 1;

            let mut j = i;
            let mut c_prime = c;
            let mut count = 0;
            while count < pounds && j < chars.len() && chars[i] == '#' {
                j += 1;
                c_prime += 1;
                count += 1;
            }

            if count != pounds {
                continue;
            }

            *idx = j;
            *col = c_prime;

            return Some(Atom { row, col: *col, filename, value: if is_c_string {
                Tkn::Lit(Lit::CString(
                    CString::new(chars[start..=end].iter().collect::<String>()).ok()?
                ))
            } else {
                Tkn::Lit(Lit::String(chars[start..=end].iter().collect()))
            }});
        }

        return None;
    }

    lex_str(filename, chars, "\"", &mut i, &mut c, row, ())?;

    let mut string = String::new();
    while i < chars.len() {
        if let Some(_) = lex_str(filename, chars, "\"", &mut i, &mut c, row, ()) {
            *idx = i;
            *col = c;
            
            return Some(Atom { row, col: *col, filename, value: if is_c_string {
                Tkn::Lit(Lit::CString(CString::new(string).ok()?))
            } else {
                Tkn::Lit(Lit::String(string))
            }});
        } else if let Some(char) = (lex_str(filename, chars, "\\\"", &mut i, &mut c, row, '\"'))
            .or_else(||             lex_str(filename, chars, "\\\t", &mut i, &mut c, row, '\t'))
            .or_else(||             lex_str(filename, chars, "\\\r", &mut i, &mut c, row, '\r'))
            .or_else(||             lex_str(filename, chars, "\\\n", &mut i, &mut c, row, '\n'))
            .or_else(||             lex_str(filename, chars, "\\\\", &mut i, &mut c, row, '\\'))
        {
            string.push(char.value);
            continue;
        }
        //TODO: add more escape codes, especially for unicode

        string.push(chars[i]);
        i += 1;
        c += 1;
    }

    return None;
}

fn lex_ident<'file>(
    filename: &'file str,
    chars: &[char],
    idx: &mut usize,
    col: &mut usize,
    row: usize,
) -> Option<Atom<'file, Tkn>> {
    let mut i = *idx;
    let mut c = *col;

    if chars[i].is_digit(10) {
        return None;
    }

    let start = i;
    while i < chars.len() {
        if chars[i].is_alphanumeric() || VALID_IDENT_SYMBOLS.contains(chars[i]) {
            i += 1;
            c += 1;
            continue;
        }
        break;
    }

    if !chars[i].is_whitespace() && !OPERATION_SYMS.contains(chars[i]) {
        return None;
    }

    let ident = chars[start..i].iter().collect::<String>();

    *idx = i;
    *col = c;

    return Some(Atom {
        value: Tkn::Ident(ident),
        row,
        col: *col,
        filename
    });
}