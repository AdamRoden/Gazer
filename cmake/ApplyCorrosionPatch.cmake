if(NOT DEFINED PATCH OR NOT DEFINED SOURCE)
    message(FATAL_ERROR "PATCH and SOURCE are required")
endif()

execute_process(
    COMMAND git apply --check "${PATCH}"
    WORKING_DIRECTORY "${SOURCE}"
    RESULT_VARIABLE _check
)
if(_check EQUAL 0)
    execute_process(
        COMMAND git apply "${PATCH}"
        WORKING_DIRECTORY "${SOURCE}"
        RESULT_VARIABLE _applied
    )
    if(NOT _applied EQUAL 0)
        message(FATAL_ERROR "git apply failed for ${PATCH}")
    endif()
else()
    execute_process(
        COMMAND git apply --reverse --check "${PATCH}"
        WORKING_DIRECTORY "${SOURCE}"
        RESULT_VARIABLE _reverse
    )
    if(NOT _reverse EQUAL 0)
        message(FATAL_ERROR "Corrosion patch does not apply: ${PATCH}")
    endif()
endif()
