if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage') {
    $global:__sdeditOriginalPrompt = $function:prompt
    function global:prompt {
        $promptText = & $global:__sdeditOriginalPrompt
        try {
            $location = $ExecutionContext.SessionState.Path.CurrentLocation
            if ($location.Provider.Name -eq 'FileSystem') {
                $uri = [uri]::new($location.ProviderPath).AbsoluteUri
                [Console]::Write("$([char]27)]7;$uri$([char]7)")
            }
        } catch {
            # Keep the prompt available when the location cannot be reported.
        }
        $promptText
    }
}
