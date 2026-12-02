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
