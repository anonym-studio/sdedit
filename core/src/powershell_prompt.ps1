if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage') {
    $global:__sdeditOriginalPrompt = $function:prompt
    function global:prompt {
        $promptText = & $global:__sdeditOriginalPrompt
        try {
            $location = $ExecutionContext.SessionState.Path.CurrentLocation
            if ($location.Provider.Name -eq 'FileSystem') {
                [Console]::Write(([string][char]27 + ']9;9;' + $location.ProviderPath + [char]7))
            }
        } catch {
            # Keep the prompt available when the location cannot be reported.
        }
        $promptText
    }
}
