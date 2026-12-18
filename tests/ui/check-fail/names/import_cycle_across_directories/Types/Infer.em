import Types.Unify

pub infer : Int -> <Panic> String
infer n = Unify.unify n
