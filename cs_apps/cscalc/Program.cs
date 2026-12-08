// A calculator in C#, running on VenusOS as WebAssembly.
//
//   cscalc "2 + 3 * 4"      one expression from the command line
//   cscalc                  one expression per line, until an empty line or the end of input
//
// Numbers are decimal (2.5, 1e3); the operators are + - * / % and ^ (power), with the usual
// precedence and parentheses. `ans` is the last result; sqrt, abs, sin, cos, tan, ln, log,
// round and floor are functions, pi and e constants.
using System;
using System.Globalization;

static class Calc
{
    static int Main(string[] args)
    {
        double ans = 0;
        if (args.Length > 0)
        {
            return Evaluate(string.Join(" ", args), ref ans) ? 0 : 1;
        }
        // The prompt shows also when the lines come from a pipe or a file: .NET on WASI cannot
        // tell (Console.IsInputRedirected is always true there).
        Console.WriteLine("C# calculator on VenusOS. An empty line ends it.");
        while (true)
        {
            Console.Write("calc> ");
            string? line = Console.ReadLine();
            if (line == null)
            {
                Console.WriteLine();
            }
            if (string.IsNullOrWhiteSpace(line))
            {
                return 0;
            }
            Evaluate(line, ref ans);
        }
    }

    /// Print the value of `text`, or what is wrong with it.
    static bool Evaluate(string text, ref double ans)
    {
        try
        {
            ans = new Parser(text, ans).Parse();
            Console.WriteLine(ans.ToString("G15", CultureInfo.InvariantCulture));
            return true;
        }
        catch (FormatException err)
        {
            Console.WriteLine($"error: {err.Message}");
            return false;
        }
    }
}

/// Recursive descent, one method per precedence level:
///   sum     = product { ("+" | "-") product }
///   product = power { ("*" | "/" | "%") power }
///   power   = unary [ "^" power ]               (right to left: 2^3^2 = 2^9)
///   unary   = "-" unary | atom
///   atom    = number | name | name "(" sum ")" | "(" sum ")"
sealed class Parser
{
    readonly string text;
    readonly double ans;
    int pos;

    public Parser(string text, double ans)
    {
        this.text = text;
        this.ans = ans;
    }

    public double Parse()
    {
        double value = Sum();
        SkipSpaces();
        if (pos < text.Length)
        {
            throw new FormatException($"unexpected '{text[pos]}' at {pos + 1}");
        }
        return value;
    }

    double Sum()
    {
        double value = Product();
        while (true)
        {
            if (Take('+')) value += Product();
            else if (Take('-')) value -= Product();
            else return value;
        }
    }

    double Product()
    {
        double value = Power();
        while (true)
        {
            if (Take('*')) value *= Power();
            else if (Take('/'))
            {
                double divisor = Power();
                if (divisor == 0) throw new FormatException("division by zero");
                value /= divisor;
            }
            else if (Take('%')) value %= Power();
            else return value;
        }
    }

    double Power()
    {
        double value = Unary();
        return Take('^') ? Math.Pow(value, Power()) : value;
    }

    double Unary() => Take('-') ? -Unary() : Take('+') ? Unary() : Atom();

    double Atom()
    {
        SkipSpaces();
        if (Take('('))
        {
            double value = Sum();
            Expect(')');
            return value;
        }
        if (pos < text.Length && (char.IsDigit(text[pos]) || text[pos] == '.'))
        {
            return Number();
        }
        if (pos < text.Length && char.IsLetter(text[pos]))
        {
            return Name();
        }
        throw new FormatException(pos < text.Length ? $"unexpected '{text[pos]}' at {pos + 1}" : "the expression ends too soon");
    }

    double Number()
    {
        int start = pos;
        while (pos < text.Length && (char.IsDigit(text[pos]) || text[pos] == '.')) pos++;
        if (pos < text.Length && (text[pos] == 'e' || text[pos] == 'E'))
        {
            pos++;
            if (pos < text.Length && (text[pos] == '+' || text[pos] == '-')) pos++;
            while (pos < text.Length && char.IsDigit(text[pos])) pos++;
        }
        string digits = text[start..pos];
        if (!double.TryParse(digits, NumberStyles.Float, CultureInfo.InvariantCulture, out double value))
        {
            throw new FormatException($"'{digits}' is not a number");
        }
        return value;
    }

    double Name()
    {
        int start = pos;
        while (pos < text.Length && char.IsLetter(text[pos])) pos++;
        string name = text[start..pos].ToLowerInvariant();
        switch (name)
        {
            case "pi": return Math.PI;
            case "e": return Math.E;
            case "ans": return ans;
        }
        Func<double, double>? function = name switch
        {
            "sqrt" => Math.Sqrt,
            "abs" => Math.Abs,
            "sin" => Math.Sin,
            "cos" => Math.Cos,
            "tan" => Math.Tan,
            "ln" => Math.Log,
            "log" => Math.Log10,
            "round" => Math.Round,
            "floor" => Math.Floor,
            _ => null,
        };
        if (function == null)
        {
            throw new FormatException($"unknown name '{name}'");
        }
        Expect('(');
        double argument = Sum();
        Expect(')');
        return function(argument);
    }

    bool Take(char c)
    {
        SkipSpaces();
        if (pos < text.Length && text[pos] == c)
        {
            pos++;
            return true;
        }
        return false;
    }

    void Expect(char c)
    {
        if (!Take(c)) throw new FormatException($"'{c}' expected at {pos + 1}");
    }

    void SkipSpaces()
    {
        while (pos < text.Length && char.IsWhiteSpace(text[pos])) pos++;
    }
}
