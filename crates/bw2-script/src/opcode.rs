macro_rules! opcodes {
    ($($name:ident = $value:literal, $text:literal;)*) => {
        /// Nomi e numerazione dalla tabella interna di ScriptLibraryR.dll.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u32)]
        pub enum Opcode { $($name = $value,)* }
        impl Opcode {
            pub fn from_u32(v: u32) -> Option<Self> {
                match v { $($value => Some(Self::$name),)* _ => None }
            }
            pub fn mnemonic(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }
        }
    };
}
opcodes! {
    End = 0, "END"; Wait = 1, "WAIT"; Push = 2, "PUSH"; Pop = 3, "POP"; Add = 4, "ADD";
    Call = 5, "CALL"; Minus = 6, "MINUS"; UMinus = 7, "UMINUS"; Times = 8, "TIMES";
    Divide = 9, "DIVIDE"; Power = 10, "POWER"; BitwiseAnd = 11, "BITWISEAND";
    Modulus = 12, "MODULUS"; Not = 13, "NOT"; And = 14, "AND"; Or = 15, "OR"; Eq = 16, "EQ";
    Neq = 17, "NEQ"; Geq = 18, "GEQ"; Leq = 19, "LEQ"; Gt = 20, "GT"; Lt = 21, "LT";
    Jump = 22, "JUMP"; Sleep = 23, "SLEEP"; Except = 24, "EXCEPT"; IntCast = 25, "INTCAST";
    Run = 26, "RUN"; EndExcept = 27, "ENDEXCEPT"; RetExcept = 28, "RETEXCEPT";
    FailExcept = 29, "FAILEXCEPT"; BrkExcept = 30, "BRKEXCEPT"; Swap = 31, "SWAP";
    StackCopy = 32, "STACKCOPY"; Line = 33, "LINE"; RefAndOffsetPush = 34, "REF_AND_OFFSET_PUSH";
    RefAndOffsetPop = 35, "REF_AND_OFFSET_POP"; RefPush = 36, "REF_PUSH"; RefAddPush = 37, "REF_ADD_PUSH";
    // Presente negli script ma senza nome ne' gestore in ScriptLibraryR.dll.
    // L'operando e' un indirizzo di codice; la semantica resta da determinare.
    Unknown47 = 47, "UNKNOWN_47";
}
