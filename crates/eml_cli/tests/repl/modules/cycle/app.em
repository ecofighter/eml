import Lay.A
import Lay.B

start : Int -> <Panic> String
start n = A.ping n ++ " " ++ B.pong n
