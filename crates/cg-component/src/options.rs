use std::fmt;
use std::str::FromStr;

/// The option sets the PHP components validate at runtime (`Badge::COLORS`, `Action::SIZES`, …),
/// as enums so Rust callers can't pass an invalid one. Templates parse them from strings...
macro_rules! options {
    ($(#[$meta:meta])* $name:ident ($label:literal) { $($variant:ident => $value:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $value),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($value => Ok(Self::$variant),)+
                    other => Err(format!(
                        "{} 不支援 [{other}]；可用：{}。",
                        $label,
                        [$($value),+].join(", "),
                    )),
                }
            }
        }
    };
}

options!(
    /// `neutral`, `primary`, `success`, `warning`, `danger`, `info`.
    Color ("color") {
        Neutral => "neutral",
        Primary => "primary",
        Success => "success",
        Warning => "warning",
        Danger => "danger",
        Info => "info",
    }
);

options!(
    /// `sm`, `md`, `lg`.
    Size ("size") {
        Sm => "sm",
        Md => "md",
        Lg => "lg",
    }
);

options!(
    /// `solid`, `outline`, `ghost`.
    Variant ("variant") {
        Solid => "solid",
        Outline => "outline",
        Ghost => "ghost",
    }
);

options!(
    /// `xs`, `sm`, `md`, `lg`, `xl`.
    IconSize ("Icon size") {
        Xs => "xs",
        Sm => "sm",
        Md => "md",
        Lg => "lg",
        Xl => "xl",
    }
);

options!(
    /// Where an action's icon sits relative to its label.
    IconPosition ("icon position") {
        Before => "before",
        After => "after",
    }
);

options!(
    /// A `<button>`'s `type`.
    ButtonType ("Button type") {
        Button => "button",
        Submit => "submit",
        Reset => "reset",
    }
);

options!(
    /// A [`Stack`](crate::Stack)'s main axis.
    Direction ("Stack direction") {
        Row => "row",
        Column => "column",
    }
);

options!(
    /// Spacing between a [`Stack`](crate::Stack)'s children.
    Gap ("Stack gap") {
        None => "none",
        Xs => "xs",
        Sm => "sm",
        Md => "md",
        Lg => "lg",
        Xl => "xl",
    }
);

options!(
    /// Cross-axis alignment (`align-items`).
    Align ("Stack align") {
        Start => "start",
        Center => "center",
        End => "end",
        Stretch => "stretch",
        Baseline => "baseline",
    }
);

options!(
    /// Main-axis distribution (`justify-content`).
    Justify ("Stack justify") {
        Start => "start",
        Center => "center",
        End => "end",
        Between => "between",
        Around => "around",
        Evenly => "evenly",
    }
);

options!(
    /// A [`Card`](crate::Card)'s accent: `default` plus the status colors.
    CardColor ("Card color") {
        Default => "default",
        Primary => "primary",
        Success => "success",
        Warning => "warning",
        Danger => "danger",
        Info => "info",
    }
);

options!(
    /// A [`ProgressBar`](crate::ProgressBar)'s fill color.
    ProgressColor ("ProgressBar color") {
        Primary => "primary",
        Success => "success",
        Warning => "warning",
        Danger => "danger",
        Info => "info",
    }
);

options!(
    /// Feedback severity (PHP `NotifyType`): `success`, `info`, `warning`, `danger`.
    FeedbackType ("Alert type") {
        Success => "success",
        Info => "info",
        Warning => "warning",
        Danger => "danger",
    }
);

options!(
    /// A [`Link`](crate::Link)'s `target`.
    LinkTarget ("Link target") {
        SelfFrame => "_self",
        Blank => "_blank",
        Parent => "_parent",
        Top => "_top",
    }
);

options!(
    /// A [`Toggle`](crate::Toggle)'s track color.
    ToggleColor ("Toggle color") {
        Primary => "primary",
        Success => "success",
        Warning => "warning",
        Danger => "danger",
    }
);

options!(
    /// Where a [`Modal`](crate::Modal) enters from: centered, or a drawer from either side.
    ModalVariant ("Modal variant") {
        Center => "center",
        Left => "left",
        Right => "right",
    }
);

options!(
    /// A [`TextInput`](crate::TextInput)'s `type`.
    InputType ("TextInput type") {
        Text => "text",
        Email => "email",
        Password => "password",
        Url => "url",
        Tel => "tel",
        Search => "search",
        Number => "number",
        Date => "date",
        Time => "time",
        DatetimeLocal => "datetime-local",
        Month => "month",
        Week => "week",
        Color => "color",
        Range => "range",
    }
);

options!(
    /// Table cell alignment: `start`, `center`, `end`.
    CellAlign ("Column align") {
        Start => "start",
        Center => "center",
        End => "end",
    }
);

options!(
    /// Container-query breakpoints for table columns and stacking: `sm`, `md`, `lg`, `xl`.
    Breakpoint ("breakpoint") {
        Sm => "sm",
        Md => "md",
        Lg => "lg",
        Xl => "xl",
    }
);

options!(
    /// Table scroll height: `sm`, `md`, `lg`, `xl`, `screen`.
    MaxHeight ("Table maxHeight") {
        Sm => "sm",
        Md => "md",
        Lg => "lg",
        Xl => "xl",
        Screen => "screen",
    }
);

options!(
    /// Where table filters show: in a `dropdown` or `inline`.
    FiltersLayout ("Table filtersLayout") {
        Dropdown => "dropdown",
        Inline => "inline",
    }
);

options!(
    /// `length` (counts the total), `simple` (no count), `cursor` (no count, no offset).
    PaginationMode ("Table paginationMode") {
        Length => "length",
        Simple => "simple",
        Cursor => "cursor",
    }
);

options!(
    /// Table image sizes: `xs` 24px, `sm` 32px, `md` 48px, `lg` 72px.
    ImageSize ("ImageColumn size") {
        Xs => "xs",
        Sm => "sm",
        Md => "md",
        Lg => "lg",
    }
);

impl ImageSize {
    #[must_use]
    pub const fn pixels(self) -> u32 {
        match self {
            Self::Xs => 24,
            Self::Sm => 32,
            Self::Md => 48,
            Self::Lg => 72,
        }
    }
}

options!(
    /// Editable table cell input types.
    CellInputType ("TextInputColumn type") {
        Text => "text",
        Number => "number",
        Email => "email",
        Url => "url",
        Tel => "tel",
        Date => "date",
        Time => "time",
        DateTimeLocal => "datetime-local",
    }
);
