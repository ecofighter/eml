import Hir.Lower
import Types.Infer

pub unify : Int -> <Panic> String
unify n = Lower.lower n
