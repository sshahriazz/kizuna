-- Appearance for identities (C34; docs/04 §0, Preferences): the theme
-- (system, light, dark, high contrast) and the increase-contrast switch
-- became mode (system, light, dark) and contrast (system, standard, high);
-- the identity is new and stays unset until the person picks one.
-- kizuna.identity.v1.Preferences reserves the old fields (1 and 7).
--
-- Each stored 'appearance' row with an old key is moved:
--   theme system, light or dark -> that mode;
--   theme high_contrast         -> contrast high (the mode stays unset: system);
--   increase_contrast (either)  -> contrast system, unless the theme gave high.
-- A mode or contrast already there is kept. A row that changes gets a new
-- version, as every change does. Rows without an old key are untouched.
UPDATE identity.user_preferences
SET value = jsonb_strip_nulls(jsonb_build_object(
        'mode', CASE value ->> 'theme'
                  WHEN 'system' THEN 'system'
                  WHEN 'light' THEN 'light'
                  WHEN 'dark' THEN 'dark'
                END,
        'contrast', CASE
                      WHEN value ->> 'theme' = 'high_contrast' THEN 'high'
                      WHEN value ? 'increase_contrast' THEN 'system'
                    END))
      || (value - 'theme' - 'increase_contrast'),
    version = version + 1,
    updated_at = now()
WHERE kind = 'appearance'
  AND (value ? 'theme' OR value ? 'increase_contrast');
