// Splits a statement into tokens.
namespace Minidb;

public enum Tok
{
    Num,     // digits
    Str,     // 'text'
    Ident,   // lower case name
    Keyword, // a keyword in any case
    Sym,     // punctuation and operators
    Bad,     // anything the grammar never accepts
    End,     // end of the statement
}

public sealed class Token
{
    public Tok Kind;
    public string Text = ""; // as written
    public string Word = ""; // keyword in upper case, or the contents of a string
    public long Num;         // value of a number
    public int Pos;          // byte offset of the first byte
    public int End;          // byte offset after the last byte
}

public static class Lexer
{
    const int MaxDigits = 18;

    static readonly HashSet<string> Keywords = new()
    {
        "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
        "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
        "INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
        "COUNT", "SUM", "MIN", "MAX", "AVG",
    };

    public static bool IsKeyword(string w) => Keywords.Contains(w);

    static bool IsDigit(char c) => c >= '0' && c <= '9';

    static bool IsLetter(char c) => (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';

    static bool IsSpace(char c) => c == ' ' || c == '\t' || c == '\n' || c == '\r';

    static Token Make(Tok kind, string src, int pos, int end)
    {
        var text = src[pos..end];
        return new Token { Kind = kind, Text = text, Word = text, Pos = pos, End = end };
    }

    // length of the symbol at i, 0 if there is none
    static int SymbolLen(string src, int i)
    {
        char c = src[i];
        char next = i + 1 < src.Length ? src[i + 1] : '\0';
        if ((c == '!' || c == '<' || c == '>') && next == '=')
        {
            return 2;
        }
        return c switch
        {
            ',' or '(' or ')' or '*' or '+' or '-' or '/' or '%' or '.' or '=' or '<' or '>' or ';' => 1,
            _ => 0,
        };
    }

    // All tokens of src; the last one is always Tok.End.
    public static List<Token> Tokenize(string src)
    {
        var toks = new List<Token>();
        int n = src.Length;
        int i = 0;
        while (i < n)
        {
            char c = src[i];
            if (IsSpace(c))
            {
                i++;
                continue;
            }
            int start = i;
            if (IsDigit(c))
            {
                while (i < n && IsDigit(src[i]))
                {
                    i++;
                }
                var t = Make(Tok.Num, src, start, i);
                if (t.Text.Length > MaxDigits)
                {
                    t.Kind = Tok.Bad;
                }
                else
                {
                    t.Num = long.Parse(t.Text);
                }
                toks.Add(t);
            }
            else if (IsLetter(c))
            {
                while (i < n && (IsLetter(src[i]) || IsDigit(src[i])))
                {
                    i++;
                }
                var t = Make(Tok.Ident, src, start, i);
                var up = t.Text.ToUpperInvariant();
                if (IsKeyword(up))
                {
                    t.Kind = Tok.Keyword;
                    t.Word = up;
                }
                else if (t.Text != t.Text.ToLowerInvariant())
                {
                    t.Kind = Tok.Bad;
                }
                toks.Add(t);
            }
            else if (c == '\'')
            {
                i++;
                while (i < n && src[i] != '\'')
                {
                    i++;
                }
                if (i >= n)
                {
                    toks.Add(Make(Tok.Bad, src, start, n));
                }
                else
                {
                    i++;
                    var t = Make(Tok.Str, src, start, i);
                    t.Word = src[(start + 1)..(i - 1)];
                    toks.Add(t);
                }
            }
            else
            {
                int k = SymbolLen(src, i);
                if (k == 0)
                {
                    i++;
                    toks.Add(Make(Tok.Bad, src, start, i));
                }
                else
                {
                    i += k;
                    toks.Add(Make(Tok.Sym, src, start, i));
                }
            }
        }
        toks.Add(new Token { Kind = Tok.End, Text = "end", Word = "", Pos = n, End = n });
        return toks;
    }
}
