/// An enum whose values are the rows of a table. The first column holds the words for people, which document the value
/// too; every other column gets a function.
macro_rules! table {
    ($(#[$about:meta])* $vis:vis enum $name:ident { $($(#[$fact_about:meta])* $fact_vis:vis $fact:ident: $type:ty,)* }
    $($item:ident $words:literal $(, $value:expr)*;)*) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        $vis enum $name { $(#[doc = $words] $item,)* }

        const _: () = {
            struct Facts { $($fact: $type,)* }

            impl $name {
                /// All of them in their order.
                pub const ALL: &[Self] = &[$(Self::$item,)*];

                const fn facts(self) -> Facts {
                    const fn facts($($fact: $type,)*) -> Facts { Facts { $($fact,)* } }
                    match self { $(Self::$item => facts($($value,)*),)* }
                }

                /// What people call it.
                pub const fn words(self) -> &'static str {
                    match self { $(Self::$item => $words,)* }
                }

                $($(#[$fact_about])* $fact_vis const fn $fact(self) -> $type { self.facts().$fact })*
            }
        };
    };
}
pub(crate) use table;
