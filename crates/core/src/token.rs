use crate::lexer::string::{extract_multiline_string, extract_string};
use logos::{Lexer, Logos};

#[derive(Logos, Debug, PartialEq)]
#[logos(error = LexerError)]
#[logos(skip r"[ \t\r\n]+")]
#[logos(skip(r"//[^\r\n]*", skip_comment, allow_greedy = true))]
pub enum Token {
    // Keywords
    #[token("const")]
    Const,
    #[token("component")]
    Component,
    #[token("message")]
    Message,
    #[token("modal")]
    Modal,
    #[token("struct")]
    Struct,
    #[token("for")]
    For,
    #[token("in")]
    In,
    #[token("if")]
    If,
    #[token("else")]
    Else,

    // Punctuation
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    #[token(".")]
    Dot,
    #[token("!")]
    Bang,
    #[token("<")]
    Less,
    #[token(">")]
    Greater,
    #[token("=")]
    Eq,
    #[token("==")]
    EqEq,
    #[token("!=")]
    NotEq,
    #[token("<=")]
    LessEq,
    #[token(">=")]
    GreaterEq,

    // Shared components
    #[token("text")]
    TextDisplay,
    #[token("string_select")]
    StringSelect,
    #[token("option")]
    Option,
    #[token("user_select", |_| SelectKind::User)]
    #[token("role_select", |_| SelectKind::Role)]
    #[token("mentionable_select", |_| SelectKind::Mentionable)]
    #[token("channel_select", |_| SelectKind::Channel)]
    Select(SelectKind),

    // Message components
    #[token("primary", |_| ButtonStyle::Primary)]
    #[token("secondary", |_| ButtonStyle::Secondary)]
    #[token("success", |_| ButtonStyle::Success)]
    #[token("danger", |_| ButtonStyle::Danger)]
    #[token("premium", |_| ButtonStyle::Premium)]
    #[token("link", |_| ButtonStyle::Link)]
    Button(ButtonStyle),
    #[token("action_row")]
    ActionRow,
    #[token("section")]
    Section,
    #[token("thumbnail")]
    Thumbnail,
    #[token("media_gallery")]
    MediaGallery,
    #[token("media")]
    Media,
    #[token("file")]
    File,
    #[token("separator")]
    Separator,
    #[token("container")]
    Container,
    #[token("collapsible")]
    Collapsible,
    #[token("item")]
    CollapsibleItem,
    #[token("overflow_menu")]
    OverflowMenu,
    #[token("group")]
    OverflowGroup,
    #[token("menu_action_item")]
    MenuActionItem,

    // Modal components
    #[token("label")]
    Label,
    #[token("file_upload")]
    FileUpload,
    #[token("radio_group")]
    RadioGroup,
    #[token("checkbox_group")]
    CheckboxGroup,
    #[token("checkbox")]
    Checkbox,
    #[token("color_picker")]
    ColorPicker,

    // TextInput aliases
    #[token("short", |_| TextInputStyle::Short)]
    #[token("paragraph", |_| TextInputStyle::Paragraph)]
    TextInput(TextInputStyle),

    // Data types and values
    #[token("List", |_| DataType::List)]
    #[token("String", |_| DataType::String)]
    #[token("Int", |_| DataType::Int)]
    #[token("Float", |_| DataType::Float)]
    #[token("Bool", |_| DataType::Bool)]
    #[token("Timestamp", |_| DataType::Timestamp)]
    #[token("Color", |_| DataType::Color)]
    #[token("Category", |_| DataType::Category)]
    #[token("Channel", |_| DataType::Channel)]
    #[token("ChannelType", |_| DataType::ChannelType)]
    #[token("Mentionable", |_| DataType::Mentionable)]
    #[token("User", |_| DataType::User)]
    #[token("Role", |_| DataType::Role)]
    Type(DataType),

    #[token("\"", extract_string)]
    #[token("\"\"\"", extract_multiline_string)]
    StringValue(String),

    #[regex(r"-?[0-9]+", extract_integer)]
    IntValue(i128),

    #[regex(r"-?[0-9]+(\.[0-9]+([eE][+-]?[0-9]+)?|[eE][+-]?[0-9]+)", extract_float)]
    FloatValue(f64),

    #[token("true", |_| true)]
    #[token("false", |_| false)]
    BoolValue(bool),

    // Ident
    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
    Ident,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum LexerError {
    #[default]
    UnexpectedCharacter,
    InvalidInteger,
    InvalidFloat,
    UnterminatedString,
    InvalidEscape,
    StandaloneComment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    List,
    String,
    Int,
    Float,
    Bool,

    Timestamp,
    Color,

    Category,
    Channel,
    ChannelType,
    Mentionable,
    User,
    Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Success,
    Danger,
    Premium,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectKind {
    User,
    Role,
    Mentionable,
    Channel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputStyle {
    Short,
    Paragraph,
}

fn extract_integer(lex: &mut Lexer<'_, Token>) -> Result<i128, LexerError> {
    lex.slice()
        .parse::<i128>()
        .map_err(|_| LexerError::InvalidInteger)
}

fn extract_float(lex: &mut Lexer<'_, Token>) -> Result<f64, LexerError> {
    let value = lex
        .slice()
        .parse::<f64>()
        .map_err(|_| LexerError::InvalidFloat)?;

    if !value.is_finite() {
        return Err(LexerError::InvalidFloat);
    }

    Ok(value)
}

fn skip_comment(lex: &mut Lexer<'_, Token>) -> Result<logos::Skip, LexerError> {
    let before = &lex.source()[..lex.span().start];
    let code = before.trim_end_matches([' ', '\t']);

    if code.is_empty() || code.ends_with(['\r', '\n']) {
        return Err(LexerError::StandaloneComment);
    }

    Ok(logos::Skip)
}
