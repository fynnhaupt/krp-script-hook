# Offer only checked functions

Scripts get no raw engine calls and no memory addresses from the hook, only functions of the SDK that check their arguments. Wrong arguments to an engine call close the game, and addresses change with every version of it. What is missing gets a function of its own.
