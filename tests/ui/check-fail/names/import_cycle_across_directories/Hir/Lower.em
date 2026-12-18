import Types.Infer

pub lower : Int -> <Panic> String
lower n = if n == 0 then "done" else Infer.infer (n - 1)
