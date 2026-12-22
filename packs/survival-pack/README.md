# Survival Pack

37 short field notes for when you have no connection: water, food, first aid,
shelter, power, radio, navigation and hazards. Plain text, no AI, no GUI and no
network needed.

```bash
muthur wiki search water
muthur wiki open "Severe bleeding"
```

In the desktop app, type `wiki water` in the AI panel.

## Limits

These notes are a memory aid. They are not medical or rescue training and do
not replace local emergency services. Learn first aid from a course, and read
the linked guidance while you are still online.

## Sources

The text is written for MUTHUR and licensed CC-BY-4.0. Each entry names what it
is based on. Numbers in the water, food, first aid, heat, cold, carbon monoxide
and hazard entries follow published guidance, last checked on 2026-12-22:

- CDC: water, food after a disaster, hypothermia and frostbite, generators
- FoodSafety.gov, CPSC, OSHA and CDC/NIOSH
- European Resuscitation Council and Resuscitation Council UK: CPR
- NHS and British Red Cross: burns
- Stop the Bleed and American Red Cross: severe bleeding
- IFRC and Rehydration Project: oral rehydration. Published home recipes differ
  in the amount of sugar (six to eight teaspoons per litre); the lower one is
  used because too much sugar can make diarrhoea worse.
- Ready.gov: supplies, earthquakes, floods, storms, chemical and radiation

Entries marked "general knowledge" cover common practice and have no single
source.

## Contributing

One JSON object per line in `wiki/survival-field-manual.jsonl` with `title`,
`category`, `source` and `text`. Safety numbers need a source. Check with
`muthur package validate packs/survival-pack`.
