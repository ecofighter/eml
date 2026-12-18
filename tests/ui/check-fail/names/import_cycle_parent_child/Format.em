import Format.Json

pub render : Int -> <Panic> String
render n = Json.number n

pub quote : String -> String
quote s = "\"" ++ s ++ "\""
