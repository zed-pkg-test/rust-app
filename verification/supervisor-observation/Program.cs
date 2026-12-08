// Independent host scalar reference, not a runtime adapter or Atto guest.
using System;
using System.Globalization;

internal static class Program
{
    private static ulong? ParseSequence(string wire)
    {
        if (wire.Length is 0 or > 20 || wire[0] == '0') return null;
        foreach (char c in wire) if (c < '0' || c > '9') return null;
        return ulong.TryParse(wire, NumberStyles.None, CultureInfo.InvariantCulture, out ulong v) ? v : null;
    }
    private static int Admit(bool authenticated, bool identity, int current, int report, ulong previous, string wire)
    {
        ulong? parsed = ParseSequence(wire);
        if (!authenticated || !identity || parsed is null) return 0;
        ulong sequence = parsed.Value;
        if (sequence == previous && current == report && current is >= 2 and <= 4) return 2;
        if (sequence > previous && ((current == 1 && report is >= 2 and <= 4)
            || (current == 2 && report is >= 3 and <= 4))) return 1;
        return 0;
    }
    private static void Main()
    {
        ulong[] values = {0, 1, 2, (1UL << 53) - 1, 1UL << 53, (1UL << 53) + 1, (1UL << 63) - 1, 1UL << 63, ulong.MaxValue};
        int[] counts = new int[3];
        for (int a = 0; a < 5; a++)
        for (int b = 0; b < 5; b++)
        for (int auth = 0; auth < 2; auth++)
        for (int identity = 0; identity < 5; identity++)
        for (int i = 0; i < values.Length; i++)
        for (int j = 0; j < values.Length; j++)
        {
            int expected = auth == 0 || identity != 0 || j == 0 ? 0 :
                i == j && a == b && a >= 2 ? 2 :
                j > i && ((a == 1 && b >= 2) || (a == 2 && b >= 3)) ? 1 : 0;
            int actual = Admit(auth == 1, identity == 0, a, b, values[i], values[j].ToString(CultureInfo.InvariantCulture));
            if (actual != expected) throw new InvalidOperationException("Admission mismatch");
            counts[actual]++;
        }
        foreach (string bad in new[] {"", "0", "01", "+1", "-1", " 1", "1\n", "1e3", "١", "18446744073709551616"})
            if (ParseSequence(bad) is not null) throw new InvalidOperationException("Malformed sequence admitted");
        if (ParseSequence("18446744073709551615") != ulong.MaxValue) throw new InvalidOperationException("Maximum rejected");
        Console.WriteLine($"{counts[0] + counts[1] + counts[2]} cases: {counts[1]} advances, {counts[2]} replays, {counts[0]} rejects");
    }
}
